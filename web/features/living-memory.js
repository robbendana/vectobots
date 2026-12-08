// SuperBot R8: Living Memory, Safe Index-First Notion Sync, and Self-Improving Playbooks.
// Mounted inside #mem-living by features/memory.js.
(() => {
  const esc = (x) => MB.esc(x);
  const LABELS = {
    active: "Active", superseded: "Superseded", archived: "Archived",
    synced: "Synced", conflict: "Conflict", local_dirty: "Local edits", pending: "Pending",
    undone: "Undone", dismissed: "Dismissed", index: "Index", current_state: "Current state", subpage: "Sub-page",
  };
  const chipLabel = (x) => LABELS[x] || x || "";
  const state = { scope: "shared", lmKind: "decision", living: null, notion: null, playbooks: null, host: null, req: 0 };

  function apiErr(err) {
    MB.toast(err?.message || "Something went wrong. Please try again.");
  }

  async function refresh() {
    if (!state.host) return;
    const seq = ++state.req;
    const scope = state.scope;
    const lmKind = state.lmKind;
    try {
      if (scope === "shared") {
        const [living, notion] = await Promise.all([
          MB.api("GET", `/api/living-memory?kind=${encodeURIComponent(lmKind)}`),
          MB.api("GET", "/api/notion-sync/state"),
        ]);
        if (seq !== state.req || state.scope !== scope) return;
        state.living = living;
        state.notion = notion;
      } else {
        const playbooks = await MB.api("GET", `/api/playbooks?botId=${encodeURIComponent(scope)}`);
        if (seq !== state.req || state.scope !== scope) return;
        state.playbooks = playbooks;
      }
    } catch (err) {
      if (seq === state.req) apiErr(err);
    }
    if (seq === state.req && state.scope === scope) draw();
  }

  function renderShared() {
    const lv = state.living || { records: [], counts: { decisions: 0, entities: 0 } };
    const ns = state.notion || { connected: false, indexReady: false, conflicts: 0, pages: [], pendingOps: [], recentLog: [] };
    const isDec = state.lmKind === "decision";

    const rows = (lv.records || []).map((r) => `
      <div class="mb-row lm-row" data-lm-id="${Number(r.id)}">
        <div class="grow">
          <div class="lm-title-line"><b translate="no">${esc(r.title)}</b> <span class="mb-chip">${esc(chipLabel(r.status))}</span></div>
          <div class="mem-text" translate="no">${esc(r.summary)}</div>
          ${r.rationale ? `<div class="mb-sub" translate="no">${esc(r.rationale)}</div>` : ""}
          <div class="mb-sub mem-mono" translate="no">${esc(r.vaultPath || "")}</div>
        </div>
        <div class="lm-acts">
          <button type="button" class="mb-btn sm" data-lm-toggle="${Number(r.id)}" data-next-status="${r.status === "archived" ? "active" : "archived"}">${r.status === "archived" ? "Restore" : "Archive"}</button>
        </div>
      </div>`).join("");

    const pageRows = (ns.pages || []).map((p) => `
      <div class="mb-row lm-row">
        <div class="grow">
          <div class="lm-title-line"><b translate="no">${esc(p.title)}</b> <span class="mb-chip">${esc(chipLabel(p.role))}</span> <span class="mb-chip ${p.status === "conflict" ? "warn" : ""}">${esc(chipLabel(p.status))}</span></div>
          <div class="mb-sub mem-mono" translate="no">${esc(p.pageId)} · ${esc((p.remoteHash || "").slice(0, 8))}</div>
        </div>
      </div>`).join("");

    const batches = [];
    const seen = new Set();
    for (const op of ns.pendingOps || []) {
      if (!seen.has(op.batchId)) {
        seen.add(op.batchId);
        batches.push(op.batchId);
      }
    }

    const opRows = (ns.pendingOps || []).map((op) => `
      <div class="mb-row lm-row" data-op-id="${Number(op.id)}">
        <div class="grow">
          <div class="lm-title-line"><b translate="no">${esc(op.summary)}</b> <span class="mb-chip ${op.status === "conflict" ? "warn" : ""}">${esc(chipLabel(op.status))}</span></div>
          <div class="mb-sub" translate="no">${esc(op.diffPreview || "")}</div>
        </div>
        <div class="lm-acts">
          <button type="button" class="mb-btn sm" data-ns-apply="${Number(op.id)}" ${op.status === "conflict" ? 'data-force="1"' : ""}>${op.status === "conflict" ? "Resolve local" : "Apply step"}</button>
          <button type="button" class="mb-btn sm" data-ns-reject="${Number(op.id)}">Reject</button>
        </div>
      </div>`).join("");

    const batchBtns = batches.map((b) => `
      <div class="lm-batch-bar">
        <button type="button" class="mb-btn primary sm" data-ns-approve-batch="${esc(b)}">Approve Index-first batch</button>
        <button type="button" class="mb-btn sm" data-ns-reject-batch="${esc(b)}">Reject batch</button>
      </div>`).join("");

    const logRows = (ns.recentLog || []).slice(0, 10).map((l) => `
      <div class="mb-row"><span class="mem-mono mb-sub" translate="no">${esc(l.role)} · ${esc(l.action)} · ${esc(l.outcome)}</span> <span class="grow mb-sub" translate="no">${esc(l.detail)}</span></div>`).join("");

    const idxLabel = ns.indexReady ? "Notion Index ready" : "Register Notion Index first";
    const modeLabel = ns.connected ? "Connected via Notion MCP" : "Local staging snapshot";
    const activeSlugs = (lv.records || []).filter((r) => r.status === "active").slice(0, 5).map((r) => r.slug);

    return `
      <section class="d-card mem-card" id="lm-card" data-lm-ready="${state.living && state.notion ? "1" : "0"}" data-lm-active-kind="${esc(state.lmKind)}">
        <div class="mb-card-head">
          <span>Living memory</span>
          <span class="spacer"></span>
          <div class="lm-seg" role="tablist">
            <button type="button" role="tab" class="mb-btn sm ${isDec ? "primary" : ""}" data-lm-kind="decision" aria-selected="${isDec}">Decision records</button>
            <button type="button" role="tab" class="mb-btn sm ${!isDec ? "primary" : ""}" data-lm-kind="entity" aria-selected="${!isDec}">Entity notes</button>
          </div>
        </div>
        <div class="mem-list">${rows || `<div class="mb-row"><span class="mb-sub">No living memory records yet.</span></div>`}</div>
        <form class="lm-form" id="lm-form">
          <input class="mb-input" name="title" maxlength="160" placeholder="${isDec ? "Decision title" : "Entity name"}" aria-label="${isDec ? "Decision title" : "Entity name"}">
          <input class="mb-input" name="summary" maxlength="600" placeholder="${isDec ? "What was decided" : "What matters about this entity"}" aria-label="Summary">
          <input class="mb-input" name="rationale" maxlength="600" placeholder="Why it matters (optional)" aria-label="Why it matters">
          <button type="submit" class="mb-btn primary">Save record</button>
        </form>
      </section>
      <section class="d-card mem-card" id="ns-card">
        <div class="mb-card-head">
          <span>Notion Shared Memory sync</span>
          <span class="spacer"></span>
          <span class="mb-chip">${esc(modeLabel)}</span>
          <span class="mb-chip ${ns.conflicts > 0 ? "warn" : ""}">${esc(idxLabel)}</span>
        </div>
        <div class="mb-sub lm-note">Always syncs the Index page before sub-pages and never overwrites conflicts silently.</div>
        <form class="lm-form" id="ns-register-form">
          <input class="mb-input" name="pageId" maxlength="80" placeholder="Index page ID" aria-label="Index page ID">
          <input class="mb-input" name="title" maxlength="160" placeholder="Index title" aria-label="Index title">
          <button type="submit" class="mb-btn sm">Register Notion Index</button>
        </form>
        <div class="lm-batch-bar">
          <button type="button" class="mb-btn sm" id="ns-propose-btn" ${activeSlugs.length && ns.indexReady ? "" : "disabled"} data-slugs="${esc(activeSlugs.join(","))}">Queue Index-first sync</button>
        </div>
        <div class="mem-list">${pageRows || `<div class="mb-row"><span class="mb-sub">No Notion pages tracked yet.</span></div>`}</div>
        ${opRows ? `<div class="mb-card-head mem-card-sep">Pending sync queue</div>${batchBtns}<div class="mem-list">${opRows}</div>` : ""}
        ${logRows ? `<details class="mem-tail"><summary>Sync audit log</summary><div class="mem-list">${logRows}</div></details>` : ""}
      </section>`;
  }

  function renderBot() {
    const pb = state.playbooks || { rules: [], editsCount: 0 };
    const rules = pb.rules || [];
    const proposed = rules.filter((r) => r.status === "proposed");
    const active = rules.filter((r) => r.status === "active");
    const past = rules.filter((r) => r.status === "undone" || r.status === "dismissed");

    const propRows = proposed.map((r) => `
      <div class="mb-row lm-row" data-pb-rule="${Number(r.id)}">
        <div class="grow">
          <div class="lm-title-line"><b translate="no">${esc(r.title)}</b> <span class="mb-chip warn">Proposal</span></div>
          <div class="mem-text" translate="no">${esc(r.ruleText)}</div>
          <div class="mb-sub" translate="no">${esc(r.example1)}</div>
          <div class="mb-sub" translate="no">${esc(r.example2)}</div>
        </div>
        <div class="lm-acts">
          <button type="button" class="mb-btn primary sm" data-pb-promote="${Number(r.id)}">Promote rule</button>
          <button type="button" class="mb-btn sm" data-pb-dismiss="${Number(r.id)}">Dismiss</button>
        </div>
      </div>`).join("");

    const activeRows = active.map((r) => `
      <div class="mb-row lm-row" data-pb-rule="${Number(r.id)}">
        <div class="grow">
          <div class="mem-text" translate="no">${esc(r.ruleText)}</div>
          <div class="mb-sub" translate="no">${esc(r.topicKey)}</div>
        </div>
        <div class="lm-acts">
          <button type="button" class="mb-btn sm" data-pb-undo="${Number(r.id)}">Undo</button>
        </div>
      </div>`).join("");

    const pastRows = past.slice(0, 5).map((r) => `
      <div class="mb-row lm-row" data-pb-rule="${Number(r.id)}">
        <div class="grow"><div class="mb-sub" translate="no">${esc(r.ruleText)}</div></div>
        <span class="mb-chip">${esc(chipLabel(r.status))}</span>
      </div>`).join("");

    return `
      <section class="d-card mem-card" id="pb-card">
        <div class="mb-card-head">
          <span>Self-improving Playbook</span>
          <span class="spacer"></span>
          <span class="mb-sub"><span>Owner edits tracked</span> <span class="mem-mono">${Number(pb.editsCount || 0)}</span></span>
        </div>
        <div class="mem-list">
          ${propRows}
          ${activeRows || (!propRows ? `<div class="mb-row"><span class="mb-sub">Edit two drafts or rules similarly and your Bot will propose a reusable rule here.</span></div>` : "")}
        </div>
        ${pastRows ? `<details class="mem-tail"><summary>Past rules</summary><div class="mem-list">${pastRows}</div></details>` : ""}
      </section>`;
  }

  function draw() {
    if (!state.host) return;
    const shared = state.scope === "shared";
    const prevKind = shared ? state.host.querySelector("#lm-card")?.dataset.lmActiveKind : null;
    const activeEl = document.activeElement && state.host.contains(document.activeElement) ? document.activeElement : null;
    const activeForm = activeEl?.closest("form")?.id || null;
    const activeName = activeEl?.getAttribute("name") || null;
    const snap = (id, fields) => {
      const form = state.host.querySelector(`#${id}`);
      if (!form) return null;
      const vals = {};
      for (const n of fields) {
        const v = form.querySelector(`[name="${n}"]`)?.value;
        if (v) vals[n] = v;
      }
      return Object.keys(vals).length ? vals : null;
    };
    const nsDraft = shared ? snap("ns-register-form", ["pageId", "title"]) : null;
    const lmDraft = shared ? snap("lm-form", ["title", "summary", "rationale"]) : null;
    state.host.innerHTML = shared ? renderShared() : renderBot();
    const restore = (id, vals) => {
      const form = vals && state.host.querySelector(`#${id}`);
      if (!form) return;
      for (const [n, v] of Object.entries(vals)) {
        const inp = form.querySelector(`[name="${n}"]`);
        if (inp) inp.value = v;
      }
    };
    restore("ns-register-form", nsDraft);
    if (prevKind === state.lmKind) restore("lm-form", lmDraft);
    if (activeForm && activeName) {
      const form = Array.from(state.host.querySelectorAll("form")).find((f) => f.id === activeForm);
      const inp = form && Array.from(form.elements).find((el) => el.name === activeName);
      inp?.focus?.({ preventScroll: true });
    }
  }

  async function onHostClick(e) {
    const kindBtn = e.target.closest("[data-lm-kind]");
    if (kindBtn) {
      state.lmKind = kindBtn.dataset.lmKind;
      await refresh();
      return;
    }
    const tog = e.target.closest("[data-lm-toggle]");
    if (tog) {
      try {
        await MB.api("PUT", `/api/living-memory/${encodeURIComponent(Number(tog.dataset.lmToggle))}`, { status: tog.dataset.nextStatus });
        MB.toast("Record updated.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const propBtn = e.target.closest("#ns-propose-btn");
    if (propBtn) {
      const slugs = (propBtn.dataset.slugs || "").split(",").filter(Boolean);
      try {
        await MB.api("POST", "/api/notion-sync/propose", { recordSlugs: slugs });
        MB.toast("Index-first sync queued.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const applyOp = e.target.closest("[data-ns-apply]");
    if (applyOp) {
      try {
        await MB.api("POST", `/api/notion-sync/ops/${encodeURIComponent(Number(applyOp.dataset.nsApply))}/apply`, applyOp.dataset.force ? { forceResolve: true } : {});
        MB.toast("Sync step applied.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const rejOp = e.target.closest("[data-ns-reject]");
    if (rejOp) {
      try {
        await MB.api("POST", `/api/notion-sync/ops/${encodeURIComponent(Number(rejOp.dataset.nsReject))}/reject`);
        MB.toast("Sync step rejected.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const appBatch = e.target.closest("[data-ns-approve-batch]");
    if (appBatch) {
      try {
        await MB.api("POST", `/api/notion-sync/batches/${encodeURIComponent(appBatch.dataset.nsApproveBatch)}/approve`);
        MB.toast("Index-first sync approved.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const rejBatch = e.target.closest("[data-ns-reject-batch]");
    if (rejBatch) {
      try {
        await MB.api("POST", `/api/notion-sync/batches/${encodeURIComponent(rejBatch.dataset.nsRejectBatch)}/reject`);
        MB.toast("Sync batch rejected.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const prom = e.target.closest("[data-pb-promote]");
    if (prom) {
      try {
        await MB.api("POST", `/api/playbooks/rules/${encodeURIComponent(Number(prom.dataset.pbPromote))}/promote`);
        MB.toast("Playbook rule promoted.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const dis = e.target.closest("[data-pb-dismiss]");
    if (dis) {
      try {
        await MB.api("POST", `/api/playbooks/rules/${encodeURIComponent(Number(dis.dataset.pbDismiss))}/dismiss`);
        MB.toast("Proposal dismissed.");
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const undo = e.target.closest("[data-pb-undo]");
    if (undo) {
      try {
        await MB.api("POST", `/api/playbooks/rules/${encodeURIComponent(Number(undo.dataset.pbUndo))}/undo`);
        MB.toast("Playbook rule undone.");
        await refresh();
      } catch (err) { apiErr(err); }
    }
  }

  async function onHostSubmit(e) {
    const nf = e.target.closest("#ns-register-form");
    if (nf) {
      e.preventDefault();
      const pageId = nf.querySelector('[name="pageId"]').value.trim();
      const title = nf.querySelector('[name="title"]').value.trim();
      if (!pageId || !title) {
        MB.toast("Give an Index page ID and title.");
        return;
      }
      try {
        await MB.api("POST", "/api/notion-sync/pull", {
          pages: [{ pageId, role: "index", title, content: `# ${title}\nRegistered Notion Index snapshot.` }],
        });
        MB.toast("Notion Index registered.");
        nf.reset();
        await refresh();
      } catch (err) { apiErr(err); }
      return;
    }
    const f = e.target.closest("#lm-form");
    if (!f) return;
    e.preventDefault();
    const title = f.querySelector('[name="title"]').value.trim();
    const summary = f.querySelector('[name="summary"]').value.trim();
    const rationale = f.querySelector('[name="rationale"]').value.trim();
    if (!title || !summary) {
      MB.toast("Title and summary are both needed.");
      return;
    }
    try {
      await MB.api("POST", "/api/living-memory", { kind: state.lmKind, title, summary, rationale });
      MB.toast("Saved.");
      f.reset();
      await refresh();
    } catch (err) { apiErr(err); }
  }

  MB.livingMemory = {
    mount(el, scope) {
      if (!el) return;
      const nextScope = scope || "shared";
      if (state.scope !== nextScope) {
        state.scope = nextScope;
        state.playbooks = null;
      }
      if (state.host !== el) {
        state.host = el;
        el.addEventListener("click", onHostClick);
        el.addEventListener("submit", onHostSubmit);
      }
      draw();
      refresh();
    },
  };
})();
