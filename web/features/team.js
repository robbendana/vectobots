// "Build my team" (spec 0.22, A2): the two doors (the New Bot window and the New sprint window) and the team card.
// The doors send the owner's words to the main Bot as a normal message and open that chat. The main Bot proposes one
// team card (kind "team"); the owner edits names, the sprint's name, the lead and each Bot's AI, removes rows, then
// Approve or Deny. Both go through POST /api/lanes/team/{mid}, which checks the edits again. The card is drawn the same
// in the chat and on Today. Everything on it is a Bot's text: shown as text, never run.
(() => {
  const { esc } = MB;
  const E = {}; // message id -> { names: {key: name}, ai: {key: id}, removed: Set, pname, lead, busy, error }
  let waitProject = 0; // when the owner approved here, the time: the next "team" event opens the new sprint

  const main = () => MB.bots().find((b) => b.primary);
  const ed = (mid) => (E[mid] ||= { names: {}, ai: {}, fields: {}, removed: new Set(), pname: null, lead: null, busy: false, error: "" });
  const isTeam = (q) => !!q && ((q.kind === "team" && !!q.team) || isBot(q)) && q.picked == null && !q.expired;
  // One drafted Bot (kind "bot"): a short filled-in summary the owner edits in place, then Create Bot or Not now.
  const isBot = (q) => !!q && q.kind === "bot" && !!q.bot;
  const FIELDS = [["name", "Name", "input", 60], ["title", "Title", "input", 600], ["owns", "What it owns", "input", 600], ["soul", "Personality", "textarea", 20480], ["memory", "What it should know", "textarea", 20480]];
  const fieldOf = (q, mid, k) => ed(mid).fields[k] ?? q.bot[k] ?? "";
  const X = `<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>`;

  // The rows still on the card, as edited.
  function rowsOf(q, mid) {
    const e = ed(mid);
    return (q.team.bots || []).filter((r) => !e.removed.has(r.key)).map((r) => ({ ...r, name: e.names[r.key] ?? r.name, ai: e.ai[r.key] ?? r.ai }));
  }
  function leadOf(q, mid, rows) {
    const e = ed(mid), p = q.team.project;
    const want = e.lead ?? p?.lead ?? "main";
    return want === "main" || String(want).startsWith("bot:") || rows.some((r) => r.key === want) ? want : "main";
  }
  function whatWords(q, n) {
    const bots = `${n} ${n === 1 ? "Bot" : "Bots"}`;
    return q.team.project ? `Creates ${bots} and the sprint` : `Creates ${bots}`;
  }

  // The card. `bare` leaves out the title (Today draws its own).
  function botHtml(q, mid) {
    const e = ed(mid);
    const rows = FIELDS.map(([k, label, kind, max]) => {
      const v = esc(fieldOf(q, mid, k));
      const box = kind === "input"
        ? `<input class="tm-f" data-tm-in="field" data-key="${k}" maxlength="${max}" value="${v}" />`
        : `<textarea class="tm-f" data-tm-in="field" data-key="${k}" rows="${k === "soul" ? 4 : 3}" maxlength="${max}">${v}</textarea>`;
      return `<label class="tm-bf"><span class="tm-k">${label}</span>${box}</label>`;
    }).join("");
    return `<div class="tm-card tm-bot" data-tm-mid="${mid}"><div class="tm-head"><b class="tm-title">${esc(q.bot.main?.name || "The main Bot")} drafted a Bot</b></div>${rows}
      <div class="tm-err" role="alert" ${e.error ? "" : "hidden"}>${esc(e.error)}</div>
      <div class="tm-btns"><button type="button" class="mb-btn signal tm-go" data-tm="approve" ${e.busy ? "disabled" : ""}>${e.busy === "approve" ? "Creating…" : "Create Bot"}</button><button type="button" class="mb-btn ghost" data-tm="deny" ${e.busy ? "disabled" : ""}>Not now</button></div></div>`;
  }

  function html(q, mid, { bare = false } = {}) {
    if (q.picked != null && isBot(q)) return `<div class="tm-card tm-done" data-tm-mid="${mid}"><span>${q.picked === 0 ? `Creating ${esc(q.bot.final?.name || q.bot.name)}.` : "Not now. Nothing was created."}</span></div>`;
    if (isBot(q)) return botHtml(q, mid);
    if (q.picked != null) return `<div class="tm-card tm-done" data-tm-mid="${mid}"><span>${q.picked === 0 ? `Approved. ${esc(q.team?.main?.name || "The main Bot")} is creating the team.` : "Denied. Nothing was created."}</span></div>`;
    const e = ed(mid), t = q.team, rows = rowsOf(q, mid), lead = leadOf(q, mid, rows);
    const lone = rows.length <= 1;
    const mainName = t.main?.name || main()?.name || "The main Bot";
    const aiOpts = (cur) => (MB.providers && MB.providers().length ? MB.providerOptions(cur) : "");
    const head = bare ? "" : `<div class="tm-head"><b class="tm-title">${q.title ? MB.u(q.title) : "Build this team?"}</b>${t.for ? `<span class="tm-for">${MB.u(t.for)}</span>` : ""}</div>`;
    const forLine = bare && t.for ? `<p class="tm-for">${MB.u(t.for)}</p>` : "";
    const proj = t.project ? `<div class="tm-proj">
        <label class="tm-pfield"><span class="tm-k">Sprint</span><input class="tm-pname" data-tm-in="pname" maxlength="60" value="${esc(e.pname ?? t.project.name)}" aria-label="Sprint name" /></label>
        ${t.project.goal ? `<div class="tm-goal ell" translate="no" title="${esc(t.project.goal)}">${esc(t.project.goal)}</div>` : ""}
        <label class="tm-lead"><span class="tm-k">Lead</span><select class="mb-input" data-tm-in="lead" aria-label="Who leads the project"><option value="main" ${lead === "main" ? "selected" : ""}>${esc(mainName)}</option>${String(t.project.lead || "").startsWith("bot:") ? `<option value="${esc(t.project.lead)}" ${lead === t.project.lead ? "selected" : ""}>${esc(t.project.leadName || "Existing Bot")}</option>` : ""}${rows.map((r) => `<option value="${esc(r.key)}" ${lead === r.key ? "selected" : ""}>${esc(r.name || "New Bot")}</option>`).join("")}</select></label>
      </div>` : "";
    const list = rows.map((r) => {
      const face = window.Faces ? Faces.svg(r.shape, r.color, 36, { state: "idle", seed: r.name || r.key }) : "";
      const ai = aiOpts(r.ai);
      return `<div class="tm-row" style="--c:${esc(r.color)}" data-key="${esc(r.key)}">
        <span class="tm-face" aria-hidden="true">${face}</span>
        <div class="tm-main"><div class="tm-line1"><input class="tm-name" data-tm-in="name" data-key="${esc(r.key)}" maxlength="60" size="${Math.max(3, Math.min(24, String(r.name || "").length + 1))}" value="${esc(r.name)}" aria-label="Name of the Bot for: ${esc(r.role)}" /><span class="tm-role ell">${MB.u(r.role)}</span></div>
          <div class="tm-lane ell" translate="no" title="${esc(r.lane)}">${esc(r.lane)}</div>
          ${r.whyNew ? `<div class="tm-why"><span class="tm-k">Why a new Bot</span> ${MB.u(r.whyNew)}</div>` : ""}</div>
        ${ai ? `<select class="tm-ai" data-tm-in="ai" data-key="${esc(r.key)}" aria-label="AI for ${esc(r.name)}">${ai}</select>` : r.aiLabel ? `<span class="mb-chip tm-aichip">${esc(r.aiLabel)}</span>` : ""}
        <button type="button" class="icon-btn sm tm-x" data-tm="remove" data-key="${esc(r.key)}" ${lone ? "disabled" : ""} title="${lone ? "Keep at least one Bot, or press Deny" : `Leave ${esc(r.name)} out`}" aria-label="Leave ${esc(r.name)} out">${X}</button>
      </div>`;
    }).join("");
    const removed = e.removed.size ? `<button type="button" class="tm-undo" data-tm="undo">Put back ${e.removed.size === 1 ? "the Bot" : `${e.removed.size} Bots`} you left out</button>` : "";
    return `<div class="tm-card" data-tm-mid="${mid}">${head}${forLine}${proj}<div class="tm-rows">${list}</div>${removed}
      <p class="tm-quiet">A Bot costs nothing until it works.</p>
      <div class="tm-err" role="alert" ${e.error ? "" : "hidden"}>${esc(e.error)}</div>
      <div class="tm-btns"><button type="button" class="mb-btn signal tm-go" data-tm="approve" ${e.busy ? "disabled" : ""}>${e.busy === "approve" ? "Creating…" : "Approve"}</button><span class="tm-what">${esc(whatWords(q, rows.length))}</span><span class="grow"></span><button type="button" class="mb-btn" data-tm="deny" ${e.busy ? "disabled" : ""}>Deny</button></div></div>`;
  }

  // Redraw one card in place (chat and Today), keeping the caret in the box being typed in.
  function redraw(mid) {
    const q = find(mid);
    if (!q) return;
    for (const el of document.querySelectorAll(`.tm-card[data-tm-mid="${mid}"]`)) {
      const bare = !!el.closest(".wt-card");
      const a = document.activeElement, inside = el.contains(a);
      const key = inside ? `[data-tm-in="${a.dataset.tmIn || ""}"]${a.dataset.key ? `[data-key="${a.dataset.key}"]` : ""}` : "";
      const tm = inside && a.dataset.tm ? `[data-tm="${a.dataset.tm}"]` : "";
      const pos = inside && a.selectionStart != null ? [a.selectionStart, a.selectionEnd] : null;
      const tmp = document.createElement("div");
      tmp.innerHTML = html(q, mid, { bare });
      el.replaceWith(tmp.firstElementChild);
      const fresh = document.querySelector(`.tm-card[data-tm-mid="${mid}"]`);
      const back = (key && a.dataset.tmIn && fresh?.querySelector(key)) || (tm && fresh?.querySelector(tm)) || (inside ? fresh?.querySelector(".tm-go") : null);
      if (back) { back.focus({ preventScroll: true }); if (pos && back.setSelectionRange) try { back.setSelectionRange(...pos); } catch {} }
    }
  }

  // The card's question, from whichever list holds it.
  const Q = {}; // message id -> question, as last drawn
  const find = (mid) => Q[mid] || null;

  async function answer(mid, approve) {
    const q = find(mid), e = ed(mid);
    if (!q || e.busy) return;
    const body = { approve };
    if (approve && isBot(q)) {
      for (const [k] of FIELDS) body[k] = fieldOf(q, mid, k).trim();
      if (!body.name) { e.error = "Give the Bot a name."; return redraw(mid); }
      if (!body.soul) { e.error = "Write a Personality, or press Not now."; return redraw(mid); }
    } else if (approve) {
      const rows = rowsOf(q, mid);
      for (const r of rows) if (!String(r.name || "").trim()) { e.error = "Every Bot needs a name."; return redraw(mid); }
      body.bots = rows.map((r) => ({ key: r.key, name: String(r.name).trim(), ...(r.ai ? { ai: r.ai } : {}) }));
      if (q.team.project) {
        const name = String(e.pname ?? q.team.project.name).trim();
        if (!name) { e.error = "Give the sprint a name."; return redraw(mid); }
        body.project = { name, lead: leadOf(q, mid, rows) };
      }
    }
    e.busy = approve ? "approve" : "deny"; e.error = "";
    redraw(mid);
    if (approve && !isBot(q) && q.team.project) waitProject = Date.now(); // before the call: the team event can come before its answer
    try {
      await MB.api("POST", `/api/lanes/${isBot(q) ? "bot" : "team"}/${mid}`, body);
      q.picked = approve ? 0 : 1; // drawn as answered until the chat reloads
      if (isBot(q)) { if (approve) q.bot.final = { name: body.name }; }
      MB.toast(approve ? (isBot(q) ? `Creating ${body.name}.` : `${q.team.main?.name || "The main Bot"} is creating the team.`) : "Nothing was created.");
    } catch (err) {
      waitProject = 0;
      e.error = err.message || "That didn't go through. Try again.";
    }
    e.busy = false;
    redraw(mid);
  }

  // One set of listeners for every team card on the page (chat and Today). Capture, so Today's card clicks stay ours.
  document.addEventListener("click", (ev) => {
    const b = ev.target.closest(".tm-card [data-tm]");
    if (!b) return;
    ev.stopPropagation();
    ev.preventDefault();
    const mid = +b.closest(".tm-card").dataset.tmMid, e = ed(mid);
    const a = b.dataset.tm;
    if (a === "approve") return void answer(mid, true);
    if (a === "deny") return void answer(mid, false);
    if (a === "remove") { e.removed.add(b.dataset.key); e.error = ""; return redraw(mid); }
    if (a === "undo") { e.removed.clear(); return redraw(mid); }
  }, true);
  document.addEventListener("input", (ev) => {
    const t = ev.target.closest?.(".tm-card [data-tm-in]");
    if (!t) return;
    const mid = +t.closest(".tm-card").dataset.tmMid, e = ed(mid);
    if (t.dataset.tmIn === "field") e.fields[t.dataset.key] = t.value;
    else if (t.dataset.tmIn === "name") {
      e.names[t.dataset.key] = t.value;
      // The lead menu shows the new name; the face keeps its look.
      const opt = t.closest(".tm-card").querySelector(`[data-tm-in="lead"] option[value="${t.dataset.key}"]`);
      if (opt) opt.textContent = t.value || "New Bot";
    } else if (t.dataset.tmIn === "pname") e.pname = t.value;
    if (e.error) { e.error = ""; const x = t.closest(".tm-card").querySelector(".tm-err"); if (x) x.hidden = true; }
  }, true);
  document.addEventListener("change", (ev) => {
    const t = ev.target.closest?.(".tm-card [data-tm-in]");
    if (!t) return;
    ev.stopPropagation();
    const mid = +t.closest(".tm-card").dataset.tmMid, e = ed(mid);
    if (t.dataset.tmIn === "lead") e.lead = t.value;
    if (t.dataset.tmIn === "ai") e.ai[t.dataset.key] = t.value;
  }, true);
  // Typing on a card is not a shortcut for the page under it (A and D on Today, the chat's keys).
  document.addEventListener("keydown", (ev) => { if (ev.target.closest?.(".tm-card [data-tm-in]")) ev.stopPropagation(); }, true);

  // In a chat: the open team card. An answered one falls back to the usual receipt ("Approved · Build this team?").
  MB.card({
    id: "team",
    match: (m) => isTeam(m.question),
    render: (m) => { Q[m.id] = m.question; return html(m.question, m.id); },
  });

  // The new sprint opens once the team is made (only for the approval given on this screen).
  MB.on("team", (e) => {
    if (!e?.projectId || !waitProject || Date.now() - waitProject > 10 * 60 * 1000) return;
    waitProject = 0;
    setTimeout(() => MB.rooms?.open?.(e.projectId), 600);
  });

  // The doors: the owner's words go to the main Bot as a normal message, and its chat opens.
  async function ask(text, forProject) {
    const m = main();
    const words = String(text || "").trim();
    if (!m || !words) return false;
    const lead = forProject ? "Build my team for a new sprint:" : "Build my team:";
    await MB.sendTo(m.id, `${lead} ${words}`);
    return true;
  }

  MB.team = {
    isTeam, isBot, ask, main,
    // Today draws the card inside its own frame.
    html: (q, mid, o) => { Q[mid] = q; return html(q, mid, o); },
  };
})();
