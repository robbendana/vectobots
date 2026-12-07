// Live dashboards and the Boards page (code id "make").
// - Hands new data to Bot-made pages: every sandboxed artifact frame that loads /kit/live.js says
//   "ready", and gets the latest value with postMessage, then every change (the "liveData" event).
//   Frames stay sandboxed without allow-same-origin; we only ever post into them.
// - Boards: start a Design, Dashboard or Whiteboard with a Bot, and see your boards.
// - MB.live.strip(): the small live tiles on Today.
(() => {
  const esc = (x) => MB.esc(x);
  const latest = {}; // artifact id -> { data, seq, at }
  let list = []; // GET /api/live
  let loaded = false;
  let boardType = "all"; // the type chip on Boards: all, design, dashboard or whiteboard
  let menuId = null; // the board whose ⋯ menu is open
  let archived = null; // archived boards, fetched when you ask for them
  const pending = {}; // botId -> { kind, at } while a Bot builds something you asked for on Make
  let host = null;
  const wt = (s) => (MB.whiteboard?.t ? MB.whiteboard.t(s) : s); // the Whiteboard words go through t() (whiteboard.js); English until the app has a language file
  const KINDS = {
    design: { name: "Design board", c: "#5b9dff", line: "Pages and mockups that present things", type: "landing-page", ph: "A one-page offer for my 2027 coaching program, in English and Spanish" },
    data: { name: "Dashboard", c: "#3fbf6f", line: "Live data that updates itself", type: "dashboard", ph: "My job search: posts found, strong fits, applications, interviews" },
    whiteboard: { name: "Whiteboard", heading: "New whiteboard", c: "var(--text-3)", line: "A flow, a plan or a map", type: "whiteboard", ph: "My client journey, from the first question to a signed offer" },
    canvas: { name: "Design", heading: "New design", c: "var(--text-3)", line: "Screens and graphics on one canvas", type: "canvas", ph: "A landing page for my coaching program, laptop and phone" }, // drawn by design.js
  };
  const isKit = (k) => k === "whiteboard" || k === "canvas"; // boards a Bot draws as a small scene, no refresh choice
  const FRESH = {
    data: [["live", "Live", "As soon as data changes"], ["hourly", "Every hour", "A script, no AI cost"], ["once", "Once", "A snapshot"]],
    design: [["once", "Once", "You ask for changes"], ["daily", "Every morning", "Rebuilt with new facts"]],
    whiteboard: [["once", "Once", ""]], // no refresh choice for a whiteboard
    canvas: [["once", "Once", ""]],
  };
  const sheet = { kind: null, bot: null, fresh: null, text: "", error: "", busy: false };

  // ---- data into frames -------------------------------------------------------------
  const idOfFrame = (f) => +((f.getAttribute("src") || "").match(/\/api\/artifacts\/(\d+)\/v\//)?.[1] || 0);
  const framesOf = (id) => [...document.querySelectorAll("iframe")].filter((f) => idOfFrame(f) === id);
  function post(win, id) {
    const d = latest[id];
    if (!win || !d || d.data == null) return;
    try { win.postMessage({ mb: "live", id, data: d.data, seq: d.seq, at: d.at }, "*"); } catch {}
  }
  function keep(id, data, seq, at) {
    if (data == null) return;
    if (latest[id] && (latest[id].seq || 0) > (seq || 0)) return;
    latest[id] = { data, seq, at };
  }
  async function fetchData(id) {
    try { const r = await MB.api("GET", `/api/artifacts/${id}/data`); keep(id, r.data, r.seq, r.at); } catch {}
    return latest[id];
  }
  addEventListener("message", async (e) => {
    if (!e.data || e.data.mb !== "ready") return;
    const f = [...document.querySelectorAll("iframe")].find((x) => x.contentWindow === e.source);
    const id = f ? idOfFrame(f) : 0;
    if (!id) return;
    if (!latest[id]) await fetchData(id);
    post(e.source, id);
  });
  MB.on("liveData", async (e) => {
    if (e.data !== undefined) keep(e.id, e.data, e.seq, e.at);
    else await fetchData(e.id);
    framesOf(e.id).forEach((f) => post(f.contentWindow, e.id));
    const row = list.find((x) => x.id === e.id);
    if (row) { row.live = { ...(row.live || {}), updatedAt: e.at, seq: e.seq }; paintTiles(e.id); }
    else loadList();
  });
  MB.on("liveFeed", () => loadList());
  MB.on("artifact", () => { loadList(); if (activeMake()) paint(); });
  MB.on("resync", loadList);

  async function loadList() {
    try { list = await MB.api("GET", "/api/live"); } catch { list = []; }
    loaded = true;
    await Promise.all(list.slice(0, 6).filter((a) => !latest[a.id]).map((a) => fetchData(a.id)));
    for (const a of (MB.review?.recent?.(200) || []).filter((x) => x.kind !== "file")) if (pending[a.botId] && a.updatedAt >= pending[a.botId].at) delete pending[a.botId];
    MB._emit?.({ type: "liveList" });
    if (activeMake()) paint();
    mountToday(true);
  }
  // Today has an empty mount point for these tiles (#wt-live-tiles); fill it whenever Today draws it.
  function mountToday(force) {
    const m = document.getElementById("wt-live-tiles");
    if (!m || (m.dataset.filled && !force)) return;
    m.dataset.filled = "1";
    m.innerHTML = strip();
  }
  new MutationObserver(() => mountToday(false)).observe(document.body, { childList: true, subtree: true });

  // ---- small pieces -----------------------------------------------------------------
  // The tile's big number: data.headline, else the first number in the data.
  function headline(id) {
    const d = latest[id]?.data;
    if (!d || typeof d !== "object") return { value: "…", label: "" };
    const h = d.headline;
    if (h && typeof h === "object" && h.value != null) return { value: String(h.value).slice(0, 14), label: String(h.label || "").slice(0, 32) };
    for (const [k, v] of Object.entries(d)) if (typeof v === "number") return { value: String(+v.toFixed(3)), label: k.replace(/[_-]+/g, " ").slice(0, 32) };
    return { value: "…", label: "" };
  }
  function trend(id) {
    const t = latest[id]?.data?.trend;
    return Array.isArray(t) ? t.filter((x) => typeof x === "number" && isFinite(x)).slice(-40) : [];
  }
  function sparkPath(a) {
    if (a.length < 2) return "";
    const lo = Math.min(...a), hi = Math.max(...a), r = hi - lo || 1;
    const d = a.map((v, i) => `${i ? "L" : "M"}${((i / (a.length - 1)) * 100).toFixed(1)} ${(28 - ((v - lo) / r) * 24).toFixed(1)}`).join("");
    return `<path class="a" d="${d}L100 30L0 30Z"/><path d="${d}" vector-effect="non-scaling-stroke"/>`;
  }
  const spark = (id) => `<svg class="lv-spark" viewBox="0 0 100 30" preserveAspectRatio="none" aria-hidden="true" data-lv-spark="${id}">${sparkPath(trend(id))}</svg>`;
  const ago = (t) => {
    if (!t) return "";
    const s = Math.max(0, Math.round((Date.now() - t) / 1000));
    return s < 60 ? MB.t("just now") : s < 3600 ? `${Math.round(s / 60)} min ago` : MB.when(t);
  };
  function pill(a) {
    const f = a.live?.feed;
    if (f?.paused) {
      const [cls, label, tip] = {
        approval: ["wait", "Needs you", "Needs you in the Bot's chat"],
        denied: ["off", "Not approved", "You didn't approve how it refreshes"],
        budget: ["off", "Budget spent", "Its budget is spent"],
      }[f.stopReason] || ["off", "Paused", "Paused"];
      return `<span class="lv-pill ${cls}" title="${tip}">${label}</span>`;
    }
    if (a.status === "pending") return `<span class="lv-pill wait">Ready to review</span>`;
    return `<span class="lv-pill">Live</span>`;
  }
  function paintTiles(id) {
    const h = headline(id);
    document.querySelectorAll(`[data-lv-val="${id}"]`).forEach((el) => {
      if (el.textContent !== h.value) { el.textContent = h.value; el.classList.remove("tick"); void el.offsetWidth; el.classList.add("tick"); }
    });
    document.querySelectorAll(`[data-lv-lab="${id}"]`).forEach((el) => (el.textContent = h.label));
    document.querySelectorAll(`[data-lv-spark="${id}"]`).forEach((el) => (el.innerHTML = sparkPath(trend(id))));
    document.querySelectorAll(`[data-lv-ago="${id}"]`).forEach((el) => (el.textContent = ago(latest[id]?.at)));
  }
  setInterval(() => document.querySelectorAll("[data-lv-ago]").forEach((el) => (el.textContent = ago(latest[+el.dataset.lvAgo]?.at))), 15000);

  function tile(a, i) {
    const b = MB.bot(a.botId), h = headline(a.id);
    return `<button class="lv-tile mo-enter" data-live-open="${a.id}" data-k="lv${a.id}" style="--c:${esc(b?.color || "#5b9dff")};--i:${i + 4}">
      <span class="lv-hd">${b ? MB.avatarP(b, 22, { state: "idle", still: true, dot: false }) : ""}<span class="ell">${MB.u(a.title)}</span>${pill(a)}</span>
      <strong data-lv-val="${a.id}">${esc(h.value)}</strong><small data-lv-lab="${a.id}">${esc(h.label)}</small>${spark(a.id)}</button>`;
  }

  // ---- Today ------------------------------------------------------------------------
  const live = () => list.filter((a) => !(a.live?.feed?.paused && a.live?.feed?.stopReason === "owner"));
  function strip() {
    if (!loaded) { loadList(); return ""; }
    const items = live().slice(0, 3);
    if (!items.length) return "";
    return `<section class="lv-strip" aria-label="Live dashboards"><div class="lv-lbl">Live<span class="sp"></span><button class="lv-link" data-live-all>All boards</button></div>
      <div class="lv-row">${items.map(tile).join("")}</div></section>`;
  }
  document.addEventListener("click", (e) => {
    const o = e.target.closest("[data-live-open]");
    if (o) { e.preventDefault(); return void MB.review?.open(+o.dataset.liveOpen); }
    if (e.target.closest("[data-live-all]")) { e.preventDefault(); MB.openView("make"); }
  });

  // ---- Boards -------------------------------------------------------------------------
  const activeMake = () => !!host && host.isConnected && MB.state.view === "make";
  const art = (k) => k === "data"
    ? `<span class="mk-art mk-data">${[0, 1, 2, 3, 4, 5].map((i) => `<i style="--k:${i}"></i>`).join("")}</span>`
    : `<span class="mk-art mk-design">${[0, 1, 2, 3, 4, 5].map((i) => `<i style="--k:${i}"></i>`).join("")}</span>`;

  function made() {
    const isData = (a) => a.type === "dashboard" || !!list.find((x) => x.id === a.id);
    const rows = (MB.review?.recent?.(200) || []).filter((a) => a.kind !== "file" && a.status !== "rejected").slice(0, 60) // files (.md, .docx, sheets...) live in the Library, not here
      .filter((a) => boardType === "all" || boardType === (isData(a) ? "dashboard" : a.kind === "whiteboard" ? "whiteboard" : "design"));
    const building = Object.entries(pending).map(([botId, p]) => {
      const b = MB.bot(botId);
      return `<div class="mk-item building" style="--c:${esc(b?.color || "#5b9dff")}"><span class="mk-shot"><span class="lv-pill busy">Building</span></span>
        <span class="mk-meta">${b ? MB.avatarP(b, 22) : ""}<b class="ell">${MB.u(p.title)}</b><span>${esc(wt(KINDS[p.kind].name))}</span></span></div>`;
    });
    const items = rows.map((a, i) => {
      const b = MB.bot(a.botId), lv = list.find((x) => x.id === a.id);
      const shot = lv
        ? `${pill({ ...a, live: lv.live })}<span class="mk-kpi"><small data-lv-lab="${a.id}">${esc(headline(a.id).label)}</small><strong data-lv-val="${a.id}">${esc(headline(a.id).value)}</strong></span>${spark(a.id)}`
        : `${a.status === "pending" ? `<span class="lv-pill wait">Ready to review</span>` : ""}${a.kind === "whiteboard" && MB.whiteboard ? MB.whiteboard.thumb(a.id, a.version) : a.kind === "canvas" && MB.design ? MB.design.thumb(a.id, a.version) : a.thumb ? `<img src="${esc(a.thumb)}" alt="" loading="lazy">` : `<span class="mk-lines"><i></i><i></i><i></i><i></i></span>`}`;
      return `<div class="mk-cell" style="--i:${i}"><button class="mk-more" data-mk-more="${a.id}" aria-label="More for ${esc(a.title)}" aria-haspopup="menu" data-pending="${a.status === "pending" ? 1 : 0}" data-title="${esc(a.title)}" aria-expanded="false"><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="5.5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18.5" cy="12" r="1.2"/></svg></button><button class="mk-item" data-live-open="${a.id}" style="--c:${esc(b?.color || "#5b9dff")}"><span class="mk-shot">${shot}</span>
        <span class="mk-meta">${b ? MB.avatarP(b, 22) : ""}<b class="ell">${MB.u(a.title)}</b><span>${lv || a.type === "dashboard" ? "Dashboard" : a.kind === "whiteboard" ? wt("Whiteboard") : "Design"}</span></span></button></div>`;
    });
    const all = [...building, ...items];
    return all.length ? `<div class="mk-grid">${all.join("")}</div>` : `<p class="mk-empty">No boards yet. Pick one above and a Bot builds it.</p>`;
  }

  function archivedList() {
    if (!archived.length) return `<p class="mk-empty">Nothing archived.</p>`;
    return `<div class="mk-arows">${archived.map((a) => `<div class="mk-arow"><button class="mk-alink" data-live-open="${a.id}"><b class="ell">${MB.u(a.title)}</b></button><button class="mb-btn" data-mk-unarch="${a.id}">Bring back</button></div>`).join("")}</div>`;
  }
  async function loadArchived() { try { archived = await MB.api("GET", "/api/artifacts?archived=1"); } catch { archived = []; } paint(); }
  async function act(kind, id) {
    const a = (MB.review?.recent?.(200) || []).find((x) => x.id === id) || archived?.find((x) => x.id === id);
    menuId = null;
    try {
      if (kind === "del") {
        await MB.api("DELETE", `/api/artifacts/${id}`);
        const undo = async () => { await MB.api("POST", `/api/artifacts/${id}/restore`); MB.review?.reload(); };
        if (MB.undoToast) MB.undoToast(`Deleted ${a?.title || "the board"}`, undo); else MB.toast("Deleted.");
      } else if (kind === "archive") {
        await MB.api("POST", `/api/artifacts/${id}/archive`);
        const undo = async () => { await MB.api("POST", `/api/artifacts/${id}/unarchive`); MB.review?.reload(); if (archived) loadArchived(); };
        if (MB.undoToast) MB.undoToast(`Archived ${a?.title || "the board"}`, undo); else MB.toast("Archived.");
      } else { await MB.api("POST", `/api/artifacts/${id}/unarchive`); MB.toast("Brought back."); }
    } catch (err) { MB.toast(err.message || "Couldn't do that."); }
    MB.review?.reload(); if (archived) loadArchived(); else paint();
  }
  document.addEventListener("click", (e) => {
    const t = e.target;
    const more = t.closest("[data-mk-more]");
    if (more) {
      const id = +more.dataset.mkMore;
      const name = more.dataset.title || "this board";
      return void MB.menu(more, [...(more.dataset.pending === "1" ? [] : [{ label: "Archive", icon: "archive", onClick: () => act("archive", id) }]),
        { label: "Delete…", icon: "trash", danger: true, onClick: async () => {
          if (await MB.confirm({ title: `Delete ${name}?`, body: "It goes to the Trash for 30 days. The Bot is not told.", ok: "Delete", danger: true })) act("del", id);
        } }], { title: name, label: more.getAttribute("aria-label") });
    }
    const ty = t.closest("[data-mk-type]"); if (ty) { boardType = ty.dataset.mkType; return void paint(); }
    const d = t.closest("[data-mk-del]"); if (d) return void act("del", +d.dataset.mkDel);
    const ar = t.closest("[data-mk-archive]"); if (ar) return void act("archive", +ar.dataset.mkArchive);
    const u = t.closest("[data-mk-unarch]"); if (u) return void act("unarch", +u.dataset.mkUnarch);
    if (t.closest("[data-mk-archived]")) { if (archived == null) loadArchived(); else { archived = null; paint(); } return; }
  });
  function build() {
    return `<div class="mk"><header class="mk-top"><h1>Boards</h1><span class="mono">BOTS BUILD IT · YOU REVIEW IT</span></header>
      <div class="lv-lbl">New board</div>
      <div class="mk-tiles ed-tipzone">${MB.design ? MB.design.tile() : ""}${Object.entries(KINDS).filter(([k]) => !isKit(k) && (k !== "design" || !MB.design)).map(([k, K], i) => `<button class="mk-tile" data-mk-new="${k}" aria-label="${esc(MB.t ? MB.t("New " + K.name) : "New " + K.name)}" data-tip="${esc(MB.t ? MB.t("New " + K.name) : "New " + K.name)}" style="--c:${K.c};--i:${i}">${art(k)}<span class="mk-ic" aria-hidden="true">${MB.ed ? MB.ed.icon(k === "data" ? "chart" : "design") : ""}</span><b>${K.name}</b><small>${K.line}</small></button>`).join("")}
        ${MB.whiteboard ? MB.whiteboard.tile() : ""}</div>
      <div class="lv-lbl">Your boards</div>
      ${(MB.review?.recent?.(200) || []).some((x) => x.kind !== "file" && x.status !== "rejected") || Object.keys(pending).length ? `<div class="mb-seg mk-chips ic ed-tipzone" role="group" aria-label="Filter by type">${[["all", "All", "grid"], ["design", "Design", "design"], ["dashboard", "Dashboard", "chart"], ...(MB.whiteboard ? [["whiteboard", wt("Whiteboard"), "flow"]] : [])].map(([k, t, ic]) => `<button type="button" data-mk-type="${k}" aria-pressed="${boardType === k}" class="${boardType === k ? "on" : ""}" title="${esc(t)}" aria-label="${esc(t)}" data-tip="${esc(t)}">${MB.ed.icon(ic)}</button>`).join("")}</div>` : ""}${made()}
      <button class="mk-arch" data-mk-archived aria-expanded="${archived != null}">${archived == null ? "Show archived boards" : "Hide archived boards"}</button>${archived != null ? archivedList() : ""}
    </div>`;
  }
  function paint() {
    if (!activeMake()) return;
    const top = host.scrollTop;
    host.innerHTML = build();
    host.scrollTop = top;
  }

  // The new-thing sheet. It writes a plain request to the Bot you pick; the Bot builds and publishes it.
  function openSheet(kind) {
    const bots = MB.bots().filter((b) => !b.paused);
    Object.assign(sheet, { kind, bot: sheet.bot && MB.bot(sheet.bot) ? sheet.bot : bots[0]?.id, fresh: FRESH[kind][0][0], text: "", error: "", busy: false });
    drawSheet();
  }
  function drawSheet() {
    let el = document.getElementById("mk-sheet");
    if (!sheet.kind) { el?.remove(); return; }
    if (!el) { el = document.createElement("div"); el.id = "mk-sheet"; document.body.appendChild(el); }
    const K = KINDS[sheet.kind], ta = el.querySelector("textarea");
    if (ta) sheet.text = ta.value;
    el.innerHTML = `<div class="mk-scrim" data-mk-close><div class="mk-win" role="dialog" aria-modal="true" aria-labelledby="mk-h" style="--c:${K.c}">
      <div class="mk-winh"><h2 id="mk-h">${K.heading ? esc(wt(K.heading)) : MB.t(K.name === "Dashboard" ? "New dashboard" : "New design board")}</h2><button class="mb-btn ghost" data-mk-close aria-label="Close">✕</button></div>
      <label for="mk-what">What should it show?</label><textarea id="mk-what" placeholder="${esc(wt(K.ph))}">${esc(sheet.text)}</textarea>
      <div class="mk-lab">Who builds it</div><div class="mk-picks">${MB.bots().slice(0, 8).map((b) => `<button class="mk-pick ${sheet.bot === b.id ? "on" : ""}" data-mk-bot="${b.id}" style="--c:${esc(b.color)}">${MB.avatarP(b, 22)}${esc(b.name)}</button>`).join("")}</div>
      ${isKit(sheet.kind) ? "" : `<div class="mk-lab">Keeps itself fresh</div><div class="mk-fresh">${FRESH[sheet.kind].map(([k, t, s]) => `<button class="${sheet.fresh === k ? "on" : ""}" data-mk-fresh="${k}"><b>${t}</b><small>${s}</small></button>`).join("")}</div>`}
      ${sheet.error ? `<p class="mk-err" role="alert">${esc(sheet.error)}</p>` : ""}
      <div class="mk-go"><button class="mb-btn primary" data-mk-make ${sheet.busy ? "disabled" : ""}>${sheet.busy ? "Sending…" : "Ask the Bot"}</button>
      <small>${isKit(sheet.kind) ? esc(wt("The Bot draws it and shows it to you for review. You can fix it by hand.")) : "The Bot builds it and shows it to you for review. Live refreshes show their cost in Costs."}</small></div></div></div>`;
    if (!ta) el.querySelector("textarea")?.focus();
  }
  // What the Bot is asked. Plain words plus the exact commands, so any harness can follow it.
  function request(kind, text, fresh) {
    if (kind === "canvas") return `Design this on a canvas: ${text}\n\nRead \`botctl artifact guide canvas\` first. Publish it with \`botctl artifact publish --kind canvas --file <design.json> --title "..."\`.`;
    if (kind === "whiteboard") return `Draw me a whiteboard: ${text}\n\nRead \`botctl artifact guide whiteboard\` first. Publish it with \`botctl artifact publish --kind whiteboard --file <flow.json> --title "..."\`.`;
    if (kind === "data") {
      const how = {
        live: "Keep it live: send new data with `botctl artifact data <id>` while you work, or if the numbers can be fetched by a script, set `botctl artifact feed <id> --script \"...\" --every 15m` (no AI cost).",
        hourly: "Refresh it every hour with a script: `botctl artifact feed <id> --script \"...\" --every 1h`. Only if no script can get the data, use `--bot \"...\" --every 1h --budget 1.00`.",
        once: "Publish it once. No refresh.",
      }[fresh];
      return `Make me a live dashboard: ${text}\n\nRead \`botctl artifact guide dashboard\` first. Load /kit/live.js and draw from MB.live, with a "headline" and "trend" in the data. Publish it with \`botctl artifact publish --type dashboard\`. ${how}`;
    }
    const how = fresh === "daily" ? " Rebuild it every morning with the newest facts and publish a new version with the same --id." : "";
    return `Make me a design: ${text}\n\nRead \`botctl artifact guide\` first (pick the right type: landing-page, website, mockup or logo). If it is big, publish a wireframe first. Publish it with \`botctl artifact publish\`.${how}`;
  }
  async function make() {
    const text = (document.getElementById("mk-what")?.value || "").trim();
    if (!text) { sheet.error = "Say what it should show."; return drawSheet(); }
    if (!sheet.bot) { sheet.error = "Pick a Bot."; return drawSheet(); }
    sheet.busy = true; sheet.error = ""; drawSheet();
    try {
      await MB.api("POST", `/api/bots/${sheet.bot}/messages`, { text: `${sheet.kind === "data" ? "Make me a live dashboard" : sheet.kind === "whiteboard" ? "Draw me a whiteboard" : sheet.kind === "canvas" ? "Design this on a canvas" : "Make me a design"}: ${text}`, forBot: request(sheet.kind, text, sheet.fresh) });
      pending[sheet.bot] = { kind: sheet.kind, at: Date.now(), title: text.split(/\s+/).slice(0, 6).join(" ") };
      sheet.kind = null; drawSheet();
      if (MB.state.view !== "make") MB.openView("make"); else paint();
    } catch (err) {
      sheet.busy = false; sheet.error = `Couldn't send it: ${err.message}`; drawSheet();
    }
  }
  document.addEventListener("click", (e) => {
    const t = e.target;
    const n = t.closest("[data-mk-new]");
    if (n) return void openSheet(n.dataset.mkNew);
    if (!document.getElementById("mk-sheet")) return;
    if (t.matches("[data-mk-close]") || t.closest("button[data-mk-close]")) { sheet.kind = null; return void drawSheet(); }
    const b = t.closest("[data-mk-bot]");
    if (b) { sheet.bot = b.dataset.mkBot; return void drawSheet(); }
    const f = t.closest("[data-mk-fresh]");
    if (f) { sheet.fresh = f.dataset.mkFresh; return void drawSheet(); }
    if (t.closest("[data-mk-make]")) make();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && sheet.kind) { sheet.kind = null; drawSheet(); }
  });

  MB.view({
    id: "make", title: "Boards", order: 41, group: "main", layout: "full", header: false, nav: true, // in the menu right after Library
    icon: `<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="7" height="7" rx="2"/><rect x="13" y="13" width="7" height="7" rx="2"/><path d="M16.5 4v6M13.5 7h6M4 16.5h7"/></svg>`,
    render(el) { host = el; el.classList.add("mk-host"); paint(); if (!loaded) loadList(); },
  });
  MB.on("reviewList", () => { if (activeMake()) paint(); });

  MB.live = { dropArchived: () => { archived = null; }, strip, list: () => list, latest: (id) => latest[id], open: (id) => MB.review?.open(id), reload: loadList };
  loadList();
})();
