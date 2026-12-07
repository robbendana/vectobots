// MegaBots feature: lanes (WP1). Bot lane card, soul, house rules, and the extra New Bot fields.
(() => {
  const esc = (x) => MB.esc(x);
  const FIELDS = [
    ["title", "Title", "input", "e.g. Writer"],
    ["owns", "Owns", "textarea", "What this Bot is responsible for"],
    ["does", "Does", "textarea", "What it does for the lane"],
    ["doesnt", "Doesn't", "textarea", "What it leaves to others"],
    ["reports_to", "Reports to", "input", "e.g. Anchor"],
    ["hard_rules", "Hard rules", "textarea", "Lines it never crosses"],
    ["truth", "Where truth lives", "textarea", "Where the real data is kept"],
  ];
  const SOUL_MAX = 20000;
  // The About sheet shows this card as "Its job": two lines (title, what it owns), and Edit shows every field.
  const LANE = { id: "lane", order: 10, tab: "profile", title: "Its job", compact: true, render: renderLane };
  const errText = (err) => (err && err.message) || "Something went wrong. Try again.";

  // Per Bot: what the server last said, plus what the user is editing right now.
  const cache = { profile: {}, soul: {} };
  const edit = { lane: null, soul: null }; // { id, draft, error, busy }
  let soulOpen = {}; // Bots whose long soul is expanded

  const inflight = new Set();
  async function load(id) {
    if (inflight.has(id)) return;
    inflight.add(id);
    try {
      const [p, s] = await Promise.all([MB.api("GET", `/api/bots/${id}/profile`), MB.api("GET", `/api/bots/${id}/soul`)]);
      cache.profile[id] = p;
      cache.soul[id] = s.soul || "";
    } catch (err) {
      cache.profile[id] ||= {};
      cache.soul[id] ??= "";
      console.warn("lanes: couldn't load", err);
    }
    inflight.delete(id);
    again(id);
  }

  // Draws both sections again (after a load or a live event), if that Bot's pane is open.
  function again(id) {
    if (MB.activeBot() !== id) return;
    for (const [sec, fn] of [["lane", renderLane], ["soul", renderSoul]]) {
      const box = document.querySelector(`.mb-details[data-section="${sec}"]`);
      if (box && MB.bot(id)) fn(box, MB.bot(id), sec === "lane" ? LANE : undefined);
    }
  }

  // The empty state for a Lane or Personality card: this Bot's avatar, a title, one sentence and a button.
  const emptyHtml = (bot, title, sentence, act, label) => `<div class="mb-empty ln-empty">
    <span class="bob">${MB.avatar(bot.color, bot.shape, 56, bot.id)}</span><div class="t">${esc(title)}</div><div class="s">${esc(sentence)}</div>
    <button type="button" class="mb-btn" data-ln="${act}">${esc(label)}</button></div>`;

  // Lets a text box grow with what is typed, so nothing is hidden.
  const grow = (t) => { t.style.height = "auto"; t.style.height = Math.min(t.scrollHeight + 2, 320) + "px"; };

  // ---- Lane card -----------------------------------------------------------

  function renderLane(el, bot, opts = LANE) {
    const title = esc(opts.title || "Lane");
    const p = cache.profile[bot.id];
    if (!p) {
      el.innerHTML = `<div class="d-section"><span>${title}</span></div><div class="d-card"><div class="d-item d-empty">Loading...</div></div>`;
      load(bot.id);
      return;
    }
    const ed = edit.lane?.id === bot.id ? edit.lane : null;
    if (ed) {
      el.innerHTML = `<div class="d-section"><span>${title}</span></div>
        <form class="d-card ln-form" data-ln="lane-form" novalidate>
          ${FIELDS.map(([k, label, kind, hint]) => `<label class="mb-field">${esc(label)}
            ${kind === "input"
              ? `<input data-f="${k}" maxlength="600" value="${esc(ed.draft[k] || "")}" placeholder="${esc(hint)}" />`
              : `<textarea data-f="${k}" maxlength="600" rows="2" placeholder="${esc(hint)}">${esc(ed.draft[k] || "")}</textarea>`}</label>`).join("")}
          <div class="ln-error" ${ed.error ? "" : "hidden"}>${esc(ed.error || "")}</div>
          <div class="ln-actions">
            <button type="button" class="mb-btn" data-ln="cancel-lane">Cancel</button>
            <button type="submit" class="mb-btn primary" ${ed.busy ? "disabled" : ""}>${ed.busy ? "Saving..." : "Save"}</button>
          </div>
        </form>`;
      el.querySelectorAll("textarea").forEach(grow);
    } else {
      const rows = FIELDS.filter(([k]) => (p[k] || "").trim());
      let shown = rows;
      if (opts.compact) { // title and owns; if neither is set, the first two lines that are
        const main = rows.filter(([k]) => k === "title" || k === "owns");
        shown = main.length ? main : rows.slice(0, 2);
      }
      el.innerHTML = `<div class="d-section"><span>${title}</span>${rows.length ? `<button type="button" class="mb-btn sm ln-edit" data-ln="edit-lane">Edit</button>` : ""}</div>
        <div class="d-card">${rows.length
          ? shown.map(([k, label]) => `<div class="mb-row ln-row"><div class="ln-label">${esc(label)}</div><div class="ln-val">${esc(p[k])}</div></div>`).join("")
          : `${emptyHtml(bot, "No lane yet", "A lane says what this Bot owns and what it leaves to others.", "edit-lane", "Set up lane")}`}</div>`;
    }
    el.onclick = (e) => {
      const t = e.target.closest("[data-ln]");
      if (!t) return;
      if (t.dataset.ln === "edit-lane") {
        edit.lane = { id: bot.id, draft: { ...(cache.profile[bot.id] || {}) }, error: "", busy: false };
        renderLane(el, bot, opts);
        el.querySelector("[data-f]")?.focus();
      } else if (t.dataset.ln === "cancel-lane") { edit.lane = null; renderLane(el, bot, opts); }
    };
    el.oninput = (e) => { if (edit.lane && e.target.dataset.f) { edit.lane.draft[e.target.dataset.f] = e.target.value; if (e.target.tagName === "TEXTAREA") grow(e.target); } };
    el.onsubmit = async (e) => {
      e.preventDefault();
      const cur = edit.lane;
      if (!cur) return;
      cur.busy = true; cur.error = "";
      renderLane(el, bot, opts);
      try {
        const body = {};
        for (const [k] of FIELDS) body[k] = (cur.draft[k] || "").trim();
        cache.profile[bot.id] = await MB.api("PUT", `/api/bots/${bot.id}/profile`, body);
        edit.lane = null;
        MB.toast("Lane saved");
      } catch (err) { cur.error = errText(err); cur.busy = false; }
      renderLane(el, bot, opts);
    };
  }

  // ---- Soul ----------------------------------------------------------------

  function renderSoul(el, bot) {
    const soul = cache.soul[bot.id];
    if (soul === undefined) {
      el.innerHTML = `<div class="d-section"><span>Personality</span></div><div class="d-card"><div class="d-item d-empty">Loading...</div></div>`;
      load(bot.id);
      return;
    }
    const ed = edit.soul?.id === bot.id ? edit.soul : null;
    if (ed) {
      el.innerHTML = `<div class="d-section"><span>Personality</span></div>
        <form class="d-card ln-form" novalidate>
          <label class="mb-field">Who this Bot is: personality, voice and focus
            <textarea data-mic data-f="soul" class="ln-soul-edit" maxlength="${SOUL_MAX}" placeholder="You are ... Your personality is ... Your focus is ...">${esc(ed.draft)}</textarea></label>
          <div class="ln-error" ${ed.error ? "" : "hidden"}>${esc(ed.error || "")}</div>
          <div class="ln-actions">
            <button type="button" class="mb-btn" data-ln="cancel-soul">Cancel</button>
            <button type="submit" class="mb-btn primary" ${ed.busy ? "disabled" : ""}>${ed.busy ? "Saving..." : "Save"}</button>
          </div>
        </form>`;
    } else if (!soul.trim()) {
      el.innerHTML = `<div class="d-section"><span>Personality</span></div>
        <div class="d-card">${emptyHtml(bot, "No personality yet", "The personality is who this Bot is: how it sounds and what it focuses on.", "edit-soul", "Write a personality")}</div>`;
    } else {
      const long = soul.length > 420 || soul.split("\n").length > 8;
      const open = soulOpen[bot.id];
      el.innerHTML = `<div class="d-section"><span>Personality</span><button type="button" class="mb-btn sm ln-edit" data-ln="edit-soul">Edit</button></div>
        <div class="d-card"><div class="ln-soul ${long && !open ? "clamp" : ""}">${esc(soul)}</div>
          ${long ? `<button type="button" class="ln-more-btn" data-ln="toggle-soul">${open ? "Show less" : "Show more"}</button>` : ""}</div>`;
    }
    el.onclick = (e) => {
      const t = e.target.closest("[data-ln]");
      if (!t) return;
      const k = t.dataset.ln;
      if (k === "edit-soul") {
        edit.soul = { id: bot.id, draft: cache.soul[bot.id] || "", error: "", busy: false };
        renderSoul(el, bot);
        el.querySelector("textarea")?.focus();
      } else if (k === "cancel-soul") { edit.soul = null; renderSoul(el, bot); }
      else if (k === "toggle-soul") { soulOpen[bot.id] = !soulOpen[bot.id]; renderSoul(el, bot); }
    };
    el.oninput = (e) => { if (edit.soul && e.target.dataset.f === "soul") edit.soul.draft = e.target.value; };
    el.onsubmit = async (e) => {
      e.preventDefault();
      const cur = edit.soul;
      if (!cur) return;
      cur.busy = true; cur.error = "";
      renderSoul(el, bot);
      try {
        const r = await MB.api("PUT", `/api/bots/${bot.id}/soul`, { soul: cur.draft });
        cache.soul[bot.id] = r.soul || "";
        edit.soul = null;
        MB.toast("Personality saved");
      } catch (err) { cur.error = errText(err); cur.busy = false; }
      renderSoul(el, bot);
    };
  }

  MB.detailsSection(LANE);
  MB.detailsSection({ id: "soul", order: 11, tab: "profile", render: renderSoul });
  // A change from anywhere (another tab, the chief of staff after you approve) refreshes the open pane.
  MB.on("lanes", (e) => { if (!edit.lane && !edit.soul) load(e.botId); else delete cache.profile[e.botId]; });
  MB.on("botDeleted", (e) => { delete cache.profile[e.botId]; delete cache.soul[e.botId]; });

  // ---- Settings: House rules ----------------------------------------------

  MB.settingsTab({
    id: "house-rules",
    title: "House rules",
    heading: "What every Bot knows about you",
    page: "you",
    words: "house rules every bot reads first instructions about you",
    order: 30,
    async summary() {
      const r = await MB.api("GET", "/api/house-rules");
      return r.is_default ? "Every Bot reads the default house rules" : "Every Bot reads your own house rules";
    },
    render(el) {
      el.innerHTML = `<div class="d-card ln-rules">
        <div class="ln-peek-box" id="ln-rules-peekbox">
          <div class="ln-peek" id="ln-rules-peek" aria-label="What every Bot knows about you"></div>
          <div class="mb-sub">${MB.learn("house-rules")}</div>
          <div class="ln-actions"><span class="mb-sub s-data" id="ln-rules-peekstate"></span><span class="ln-spacer"></span><button type="button" class="mb-btn" id="ln-rules-edit" disabled>Edit</button></div>
        </div>
        <div id="ln-rules-editor" hidden>
        <div class="mb-field">
          <textarea id="ln-rules-text" class="ln-rules-text" aria-label="What every Bot knows about you" maxlength="20000" placeholder="Loading..." disabled></textarea></div>
        <div class="ln-error" id="ln-rules-error" hidden></div>
        <div class="ln-actions ln-rules-actions">
          <span class="mb-sub" id="ln-rules-state"></span>
          <span class="ln-spacer"></span>
          <span id="ln-reset-box"><button type="button" class="mb-btn" id="ln-reset">Reset to default</button></span>
          <button type="button" class="mb-btn ghost" id="ln-rules-cancel">Cancel</button>
          <button type="button" class="mb-btn primary" id="ln-rules-save" disabled>Save</button>
        </div></div></div>`;
      const $ = (id) => el.querySelector(`#${id}`);
      let saved = "";
      const state = (text) => { $("ln-rules-state").textContent = text; };
      const fail = (msg) => { $("ln-rules-error").textContent = msg; $("ln-rules-error").hidden = !msg; };
      const dirty = () => $("ln-rules-text").value !== saved;
      let isDefault = false;
      const resetBox = () => { $("ln-reset-box").innerHTML = `<button type="button" class="mb-btn" id="ln-reset" ${isDefault ? "disabled" : ""}>Reset to default</button>`; };
      // Four lines of the saved rules, and an Edit button that opens the full editor in place.
      const peek = () => {
        const lines = saved.split("\n").map((l) => l.trim()).filter(Boolean);
        $("ln-rules-peek").innerHTML = lines.slice(0, 4).map((l) => `<div class="ell">${MB.esc(l)}</div>`).join("") || `<div class="ell">No rules yet.</div>`;
        $("ln-rules-peekstate").textContent = isDefault ? "Using the default rules" : "Edited by you";
      };
      const setEditing = (on) => {
        $("ln-rules-editor").hidden = !on;
        $("ln-rules-peekbox").hidden = on;
        if (on) { $("ln-rules-text").focus(); } else $("ln-rules-edit").focus();
      };
      $("ln-rules-edit").addEventListener("click", () => setEditing(true));
      $("ln-rules-cancel").addEventListener("click", () => {
        $("ln-rules-text").value = saved; $("ln-rules-text").dataset.dirty = ""; $("ln-rules-save").disabled = true; state(isDefault ? "Using the default rules" : "Edited"); fail("");
        resetBox();
        setEditing(false);
      });
      const sync = (r) => {
        saved = r.text;
        isDefault = !!r.is_default;
        $("ln-rules-edit").disabled = false;
        peek();
        $("ln-rules-text").value = r.text;
        $("ln-rules-text").dataset.dirty = "";
        $("ln-rules-text").disabled = false;
        $("ln-rules-save").disabled = true;
        resetBox();
        state(isDefault ? "Using the default rules" : "Edited");
      };
      MB.api("GET", "/api/house-rules").then(sync).catch((err) => { $("ln-rules-text").placeholder = ""; fail(errText(err)); });
      $("ln-rules-text").addEventListener("input", () => {
        $("ln-rules-save").disabled = !dirty() || !$("ln-rules-text").value.trim();
        $("ln-rules-text").dataset.dirty = dirty() ? "1" : ""; // Settings keeps this page while it holds unsaved text
        state(dirty() ? "Not saved yet" : "Saved");
        fail("");
      });
      $("ln-rules-save").addEventListener("click", async () => {
        $("ln-rules-save").disabled = true; fail("");
        try { sync(await MB.api("PUT", "/api/house-rules", { text: $("ln-rules-text").value })); state("Saved"); MB.toast("House rules saved"); setEditing(false); }
        catch (err) { fail(errText(err)); $("ln-rules-save").disabled = false; }
      });
      // Resetting replaces the text, so it asks first (in the page, not a pop-up).
      $("ln-reset-box").addEventListener("click", async (e) => {
        const b = e.target.closest("button");
        if (!b) return;
        if (b.id === "ln-reset") {
          $("ln-reset-box").innerHTML = `<span class="mb-sub">Replace your rules with the default?</span>
            <button type="button" class="mb-btn danger" id="ln-reset-yes">Yes, reset</button>
            <button type="button" class="mb-btn" id="ln-reset-no">Keep mine</button>`;
          return;
        }
        if (b.id === "ln-reset-yes") {
          try { sync(await MB.api("PUT", "/api/house-rules", { reset: true })); state("Reset to the default"); MB.toast("House rules reset"); setEditing(false); }
          catch (err) { fail(errText(err)); resetBox(); }
        } else resetBox();
      });
    },
  });

  // ---- New Bot form: title, lane, soul, starting memory ---------------------

  const form = document.getElementById("nb-form");
  const slot = form && form.querySelector("#nb-more-body");
  if (slot) {
    const box = document.createElement("div");
    box.className = "ln-nb";
    box.innerHTML = `
      <button type="button" class="ln-nb-toggle" id="ln-nb-toggle" aria-expanded="false">
        <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>More about this Bot</span></button>
      <div class="ln-nb-fields" id="ln-nb-fields" hidden>
        <label class="mb-field">Title<input id="ln-nb-title" maxlength="600" placeholder="e.g. Writer" /></label>
        <label class="mb-field">What it owns<input id="ln-nb-owns" maxlength="600" placeholder="e.g. Drafts, posts and newsletters" /></label>
        <label class="mb-field">Personality<textarea data-mic id="ln-nb-soul" rows="4" maxlength="${SOUL_MAX}" placeholder="Who it is, how it sounds, what it focuses on"></textarea></label>
        <label class="mb-field">What it should know<textarea data-mic id="ln-nb-memory" rows="3" maxlength="${SOUL_MAX}" placeholder="Facts it should know from day one"></textarea></label>
        <button type="button" class="mb-btn ghost ln-nb-draft" id="ln-nb-draft">Let Anchor draft it</button>
      </div>`;
    slot.appendChild(box);

    const f = (id) => document.getElementById(id);
    const primary = () => MB.bots().find((b) => b.primary);
    const setOpen = (open) => {
      f("ln-nb-fields").hidden = !open;
      f("ln-nb-toggle").setAttribute("aria-expanded", String(open));
      f("ln-nb-toggle").classList.toggle("open", open);
    };
    const reset = () => {
      for (const id of ["ln-nb-title", "ln-nb-owns", "ln-nb-soul", "ln-nb-memory"]) f(id).value = "";
      setOpen(false);
      f("ln-nb-draft").textContent = `Let ${primary()?.name || "the main Bot"} draft it`;
      f("ln-nb-draft").hidden = !primary();
    };
    f("ln-nb-toggle").addEventListener("click", () => setOpen(f("ln-nb-fields").hidden));
    // The window opens fresh every time: clear what was typed before.
    document.addEventListener("mb:newbot", reset); // every way of opening the window
    reset();

    f("ln-nb-draft").addEventListener("click", async () => {
      const name = document.getElementById("nb-name").value.trim();
      const p = primary();
      if (!p) return;
      if (!name) { MB.toast("Type a name for the new Bot first."); document.getElementById("nb-name").focus(); return; }
      f("ln-nb-draft").disabled = true;
      try {
        await MB.api("POST", `/api/bots/${p.id}/messages`, { text: `Draft a soul and lane for a new Bot called ${name}` });
        document.getElementById("nb-cancel").click();
        await MB.openBot(p.id);
        MB.toast(`Asked ${p.name} to draft ${name}.`);
      } catch (err) { MB.toast(errText(err)); }
      f("ln-nb-draft").disabled = false;
    });

    MB.newBotCreated(async (bot) => {
      const title = f("ln-nb-title").value.trim(), owns = f("ln-nb-owns").value.trim();
      const soul = f("ln-nb-soul").value.trim(), memory = f("ln-nb-memory").value.trim();
      const miss = [];
      if (title || owns) {
        const reports = primary()?.id !== bot.id ? primary()?.name : "";
        try { await MB.api("PUT", `/api/bots/${bot.id}/profile`, { title, owns, ...(reports ? { reports_to: reports } : {}) }); }
        catch (err) { miss.push(`lane (${errText(err)})`); }
      }
      if (soul) {
        try { await MB.api("PUT", `/api/bots/${bot.id}/soul`, { soul }); }
        catch (err) { miss.push(`soul (${errText(err)})`); }
      }
      if (memory) {
        try { await MB.api("POST", `/api/bots/${bot.id}/starting-memory`, { memory }); }
        catch (err) { miss.push(`memory (${errText(err)})`); }
      }
      delete cache.profile[bot.id]; delete cache.soul[bot.id];
      reset();
      if (miss.length) MB.toast(`${bot.name} was created, but I couldn't save its ${miss.join(" and ")}. Add it in the info pane.`, 7000);
    });
  }
})();
