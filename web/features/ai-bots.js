// MegaBots feature: Settings > AI accounts > "Which AI each Bot uses". One row per Bot: its harness, model and effort.
// Uses the same lists and the same save as the About sheet's "Runs on" and the composer.
(() => {
  const { esc } = MB;
  const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1);
  let el = null;
  const opened = new Map(); // Bot id -> true or false: what the person chose for its "Model and effort" fold (a close is kept too)
  const lists = {}; // provider id (or harness) -> the model list, once loaded
  const key = (b) => (MB.modelKey ? MB.modelKey(b) : b.harness);
  const hasProviders = () => !!(MB.providers && MB.providers().length);
  const aiName = (b) => (hasProviders() && MB.provider(b.provider) ? MB.provider(b.provider).label : MB.harnessName(b.harness));

  const names = () => {
    const hs = [...new Set(MB.bots().map(aiName))];
    return hs.length > 1 ? `${hs.slice(0, -1).join(", ")} and ${hs[hs.length - 1]}` : hs[0] || "";
  };

  function supportsEffort(b) {
    return MB.provider(b.provider)?.supportsEffort !== false;
  }

  // The models a Bot's harness offers, plus its own if the server holds an id the list does not know.
  function modelsFor(b) {
    const list = lists[key(b)] || [];
    const effOn = supportsEffort(b);
    const all = effOn ? [...new Set(list.flatMap((m) => m.efforts || []))] : [];
    const models = [{ id: "", label: "Default model", efforts: all }, ...list.map((m) => (effOn ? m : { ...m, efforts: [] }))];
    if (b.model && !list.some((m) => MB.isModel(m, b))) models.push({ id: b.model, label: b.model, efforts: all });
    return models;
  }

  function row(b) {
    const hs = MB.harnesses().includes(b.harness) ? MB.harnesses() : [b.harness, ...MB.harnesses()];
    const models = modelsFor(b);
    const cur = models.find((m) => MB.isModel(m, b)) || models[0];
    const sel = (k, label, opts, val) => `<select class="mb-input s-select" data-bot="${esc(b.id)}" data-k="${k}" aria-label="${esc(label)} for ${esc(b.name)}">${opts.map(([v, t]) => `<option value="${esc(v)}" ${v === val ? "selected" : ""}>${esc(t)}</option>`).join("")}</select>`;
    return `<div class="mb-row srow">${MB.avatarP(b, 36, { identity: true })}
      <div class="grow"><div class="s-t">${esc(b.name)}</div><div class="mb-sub s-data">${esc(MB.role(b.id) || "")}</div>${MB.aiCost(b.id) ? `<div class="mb-sub s-cost">${esc(MB.aiCost(b.id))}</div>` : ""}</div>
      <div class="s-acts ai-sels">${hasProviders()
        ? `<select class="mb-input s-select" data-bot="${esc(b.id)}" data-k="provider" aria-label="AI for ${esc(b.name)}">${MB.providerOptions(b.provider)}</select>`
        : sel("harness", "AI", hs.map((h) => [h, MB.harnessName(h)]), b.harness)}
        <details class="more ai-more" data-bot="${esc(b.id)}" ${(opened.has(b.id) ? opened.get(b.id) : !!(b.model || (supportsEffort(b) && b.effort))) ? "open" : ""}><summary><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>${supportsEffort(b) && (cur.efforts || []).length ? "Model and effort" : "Model"}</span></summary>
        ${sel("model", "Model", models.map((m) => [m.id, m.label]), cur.id)}
        ${supportsEffort(b) && (cur.efforts || []).length ? sel("effort", "Effort", [["", "Default effort"], ...cur.efforts.map((e) => [e, cap(e)])], b.effort || "") : ""}</details></div></div>`;
  }

  async function load() {
    await Promise.all([...new Set(MB.bots().map(key))].map(async (h) => { lists[h] = await MB.models(h); }));
    paint();
  }

  function paint() {
    if (!el?.isConnected) return;
    const bots = MB.bots();
    el.innerHTML = bots.length
      ? `<div class="d-card">${bots.map(row).join("")}</div>`
      : `<div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">No Bots yet</div></div></div></div>`;
  }

  async function change(select) {
    const id = select.dataset.bot, b = MB.bot(id);
    if (!b) return;
    let patch;
    if (select.dataset.k === "harness") patch = { harness: select.value, model: null, effort: null }; // another AI: start from its defaults
    else if (select.dataset.k === "provider") patch = { provider: select.value }; // the server starts it from the new AI's defaults
    else if (select.dataset.k === "model") {
      const m = modelsFor(b).find((x) => x.id === select.value);
      patch = { model: select.value || null, effort: !supportsEffort(b) || (m && b.effort && !(m.efforts || []).includes(b.effort)) ? null : b.effort || null }; // keep the effort only if the provider and new model have it
    } else patch = { effort: select.value || null };
    try {
      const saved = await MB.saveBot(id, patch);
      if (!lists[key(saved)]) lists[key(saved)] = await MB.models(key(saved));
      // Say what changed, in the friendly words the pickers show.
      const k = select.dataset.k, label = select.selectedOptions[0]?.textContent || "";
      const cur = MB.bot(id) || saved;
      MB.toast(k === "provider" ? `${cur.name} will use ${aiName(cur)}. It starts a fresh conversation; what it knows stays.`
        : k === "harness" ? `${cur.name} will use ${MB.harnessName(cur.harness)}.`
        : k === "model" ? `${cur.name} will use ${(modelsFor(cur).find((m) => MB.isModel(m, cur)) || { label }).label.replace(/^Default model$/, "the default model")}.`
        : cur.effort ? `${cur.name} will think at ${label.toLowerCase()} effort.` : `${cur.name} will use the default effort.`);
      if (k === "provider" && MB.provider(cur.provider)?.local) setTimeout(() => MB.localModels?.warnOnce(cur.provider, cur.name), 60);
    } catch (err) { MB.toast(err.message || "Couldn't change that.", { kind: "error" }); }
    paint();
  }

  // A Bot added, changed or deleted somewhere else: draw again, unless a picker here is open.
  const again = () => { if (el?.isConnected && !el.contains(document.activeElement?.closest?.("select"))) load(); };
  MB.on("bot", again);
  MB.on("botDeleted", again);

  MB.settingsTab({
    id: "ai-bots", title: "Which AI each Bot uses", order: 10, page: "ai",
    words: "ai model effort harness claude codex which ai each bot uses runs on",
    summary() {
      const n = MB.bots().length;
      return n ? `${n} ${n === 1 ? "Bot" : "Bots"} · ${names()}` : "No Bots yet";
    },
    render(host) {
      el = host;
      host.addEventListener("toggle", (e) => { const d = e.target; if (d.matches?.("details.ai-more")) opened.set(d.dataset.bot, d.open); }, true);
      host.onchange = (e) => { if (e.target.matches("select[data-bot]")) change(e.target); };
      paint();
      load();
    },
  });
})();
