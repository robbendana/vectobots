// MegaBots feature: artifacts. The Review page (gallery + detail) and the chat card for
// visual work that Bots show for approval. Bot-made pages only ever run inside
// <iframe sandbox="allow-scripts allow-popups ..."> WITHOUT allow-same-origin.
(() => {
  const esc = (x) => MB.esc(x);
  const ICON = `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3.5" y="4.5" width="17" height="12" rx="2"/><path d="M8 20h8M12 16.5V20"/><path d="M8 10.5l2.5 2.5L16 8"/></svg>`;
  const TYPE = {
    dashboard: "Dashboard", "landing-page": "Landing page", website: "Website", kanban: "Kanban board", "project-plan": "Sprint plan",
    mockup: "Mockup", logo: "Logo", document: "Document", presentation: "Presentation", other: "Other",
  };
  const STATUS = { pending: ["Ready to review", "warn"], approved: ["Approved", "ok"], rejected: ["Rejected", "bad"], changes: ["Changes requested", ""], superseded: ["Newer version published", ""], deleted: ["Deleted", ""] };
  const FILTERS = [["pending", "Ready to review"], ["approved", "Approved"], ["rejected", "Rejected"], ["all", "All"]];
  const SANDBOX = "allow-scripts allow-popups allow-popups-to-escape-sandbox"; // never allow-same-origin
  const PHONE = { w: 390, h: 760 };

  let list = [];
  let loaded = false;
  let host = null; // the page body while the page is open
  const st = { filter: "pending", id: null, rmode: null, panel: null, foldOpen: false, chat: false, chatText: "", chatBusy: false, menu: false, sheetSeen: false, origin: "make", art: null, v: null, mode: matchMedia("(max-width: 760px)").matches ? "phone" : "desktop", text: "", busy: false, error: "", confirmDel: false,
    // Comments: pins drawn by the app over the frame. Drafts wait here until "Send N comments".
    comments: [], drafts: [], cmode: false, openPin: null,
    // Files handed in for review (A3): the queue "1 of 3", what is decided in it, the box for Ask for changes / Reject, the job.
    queue: null, decided: new Set(), ask: null, done: false, job: null, dir: 0, stale: false,
    // Office files and PDFs as pages: what the server could make of this version, and the "What changed" panel.
    pv: null, changesOn: false, changes: null };
  let support = null; // GET /api/files/preview-support: which conversions this server has
  let nextQueue = null; // set by MB.review.open(id, ids): the waiting files this review goes through, oldest first
  let fromLib = false; // opened from the Library, so Back goes there
  let fromView = null; // the page a board was opened from (Boards, Today...), so Back goes there
  // The review panel on the right of a file (laptop only): hidden or shown, and remembered on this device.
  let railOff = false;
  try { railOff = localStorage.getItem("mb-rail-off") === "1"; } catch { /* storage may be blocked */ }
  // Hide or show the file's side panel. `keep` remembers the choice; a forced show (a comment arrived) does not.
  function setRail(off, keep) {
    railOff = off;
    if (keep) { try { localStorage.setItem("mb-rail-off", off ? "1" : "0"); } catch { /* fine */ } }
    document.querySelector(".rv-layout")?.classList.toggle("rail-off", off);
  }
  let hintLive = false; // the keys hint shows while this review lasts (shown once, then remembered)
  const FALLBACK_H = { desktop: 900, phone: 1600 };
  const MAX_COMMENT = 500;

  const active = () => !!host && host.isConnected && MB.state.view === "review";
  const isFile = () => st.art?.kind === "file";
  const isWb = () => st.art?.kind === "whiteboard" || st.art?.kind === "canvas"; // a Whiteboard or a Design canvas: one view for every screen, drawn by its kit (web/features/whiteboard.js, design.js)
  const BK = () => (st.art?.kind === "canvas" ? MB.design : MB.whiteboard); // the part of the app that owns the open kit board
  const kitEditing = () => !!(MB.whiteboard?.editing() || MB.design?.editing());
  const noteOf = (n) => MB.whiteboard?.note?.(n) ?? MB.design?.note?.(n) ?? n; // the owner's own whiteboard edit is stored in English and shown through t()
  const what = () => (isSheet() ? "sheet" : isFile() ? "file" : "board");
  // A sheet (csv/tsv) opens like a board: view first, the table edge to edge, Review one tap away.
  const isSheet = () => isFile() && fileKind(ver()) === "sheet";
  // Decks and web pages (HTML), PDF and Office pages (when this server can make the pages) and sheets open on the Boards screen. Pictures, other
  // files and Markdown/text keep their own page: they use the queue ("1 of 3") and the keys, which the Boards screen does not have (Markdown is an editable Doc).
  // Only PDF, Word and PowerPoint move for now; Excel, OpenDocument and epub stay on the old page until they are tested.
  // Inside a Library review queue they also stay on the old page, which has "1 of N" and the keys.
  const BOARD_PAGED = ["pdf", "docx", "pptx"];
  const pagedHere = () => PAGED.includes(ver()?.format) && !!support?.formats?.includes(ver()?.format);
  const boardish = () => !isFile() || (pagedHere() && BOARD_PAGED.includes(ver()?.format) && !st.queue) || (["sheet", "html"].includes(fileKind(ver())) && !PAGED.includes(ver()?.format));
  // What the sub line calls it: a sheet by its format, a deck or document by its type, other files by their format.
  const fileLabel = () => { const a = st.art; return !isFile() ? kindLabel(a.type) : isSheet() || !TYPE[a.type] || a.type === "other" ? kindName(ver()?.format) : TYPE[a.type]; };
  const pendingCount = () => list.filter((a) => a.status === "pending").length;
  const typeName = (t) => TYPE[t] || "Other";
  const chip = (status) => { const [label, cls] = STATUS[status] || [status, ""]; return `<span class="mb-chip ${cls} rv-status" data-status="${esc(status)}">${esc(label)}</span>`; };
  const wf = (stage) => (stage === "wireframe" ? `<span class="mb-chip rv-wire">Wireframe</span>` : "");
  // The no-blur paint is only for Windows computers, where a blurred glass panel can be drawn twice in a frame. Phones and Macs show the page as made:
  // without the blur, a bright shape behind a glass panel shows straight through and washes the white text out (seen on a phone in dark mode).
  const PAINT = /Windows/i.test(navigator.userAgent || "") ? "?paint=safe" : "";
  const rawUrl = (id, n) => `/api/artifacts/${id}/v/${n}`;
  const hashId = () => +(location.hash.match(/^#view=review&a=(\d+)/)?.[1] || 0) || null;

  // ---- data -------------------------------------------------------------------------
  async function loadList() {
    try { list = await MB.api("GET", "/api/artifacts"); loaded = true; } catch (e) { console.error(e); }
    MB.refresh();
    MB._emit({ type: "reviewList" });
    if (active() && !st.id) paintList();
  }

  async function loadDetail(id, keepVersion) {
    try {
      const art = await MB.api("GET", `/api/artifacts/${id}`);
      if (st.id !== id) return; // the owner has moved on (the next file in a queue)
      const follow = !st.art || st.art.id !== id || keepVersion === false || (st.v === st.art.currentVersion && !kitEditing()) || !art.versions.some((v) => v.version === st.v); // a whiteboard being edited stays on the version it started from
      st.art = art;
      if (follow) st.v = art.currentVersion;
      // A file has one page ("p1"); a board has Desktop and Phone.
      if (art.kind === "file") st.mode = "p1"; else if (art.kind === "whiteboard" || art.kind === "canvas") st.mode = "desktop"; else if (st.mode === "p1") st.mode = matchMedia("(max-width: 760px)").matches ? "phone" : "desktop";
      st.error = "";
      st.comments = await MB.api("GET", `/api/artifacts/${id}/comments`).catch(() => []);
      if (art.kind === "file") { loadJob(art); await loadSupport(); }
    } catch (e) { st.art = null; st.error = e.message || "Couldn't open that."; }
    if (st.id === id) paintDetail();
  }

  async function loadSupport() {
    try { support = await MB.api("GET", "/api/files/preview-support"); } catch { support = { formats: [] }; }
  }

  // The job a file belongs to: its title, project and cost so far (best effort; the header works without it).
  const jobCache = {};
  async function loadJob(art) {
    if (!art.jobId || !/^\d+$/.test(String(art.jobId))) { st.job = null; return; }
    st.job = jobCache[art.jobId] || null;
    try {
      const r = await MB.api("GET", `/api/jobs/${art.jobId}`);
      jobCache[art.jobId] = r.job || null;
      if (st.art && st.art.id === art.id) { st.job = jobCache[art.jobId]; if (isFile()) paintHead(); }
    } catch { /* no job page to ask: the header shows what it has */ }
  }

  // Start (or restart) the page for artifact `id`. A queue comes from MB.review.open(id, ids) or is kept while moving inside it.
  function begin(id) {
    const q = nextQueue; nextQueue = null;
    const keep = !q && st.queue && st.queue.includes(id) && !st.stale;
    if (q) { st.queue = q; st.decided = new Set(); } else if (!keep) { st.queue = null; st.decided = new Set(); }
    st.fromLibrary = !!q || fromLib; fromLib = false; st.stale = false;
    st.id = id; st.art = null; st.v = null; st.text = ""; st.error = ""; st.busy = false; st.confirmDel = false; st.rmode = null; st.panel = null; st.menu = false; st.foldOpen = false; st.chat = false; st.chatText = "";
    st.origin = fromView; fromView = null;
    st.comments = []; st.drafts = []; st.cmode = false; st.openPin = null; st.ask = null; st.done = false; st.job = null;
    st.pv = null; st.changesOn = false; st.changes = null;
  }
  function openArtifact(id) {
    begin(id);
    if (!active()) return;
    if (!(st.queue && st.dir)) paintDetail(); // inside a queue the page you are on stays until the next one is ready
    loadDetail(id);
  }
  // Back goes to the page you came from (Library, Boards, Today, a chat...). With no page to go back to (a link, a reload),
  // a file goes to the Library and a board goes to Boards.
  const homeView = () => ((st.art ? isFile() : st.fromLibrary || !!st.queue) ? "library" : "make");
  const backTo = () => (st.origin && st.origin !== "review" && MB._allViews?.().some((v) => v.id === st.origin) ? st.origin : homeView());
  // A project in VectoCode comes back as itself (same project, same tab), not as its start page.
  const goBack = (to) => { const h = to === "code" && MB.codeReturnHash ? MB.codeReturnHash() : null; if (h) location.hash = h; else MB.openView(to); };
  const backName = () => MB.t(MB._allViews?.().find((v) => v.id === backTo())?.title || "Boards");
  function closeArtifact() {
    if (st.art?.kind === "file" || st.queue) { leaveFile(); return; }
    if (st.art) { // a board: Back goes to the page it was opened from (Boards unless it came from elsewhere)
      const to = backTo();
      st.id = null; st.art = null; st.origin = null;
      goBack(to);
      return;
    }
    st.id = null; st.art = null;
    if (hashId()) history.replaceState(null, "", "#view=review");
    if (active()) { paintList(); loadList(); }
  }
  // A file goes back to the page it was opened from; with none, to the Library, where files are found.
  function leaveFile() {
    const to = backTo();
    st.id = null; st.art = null; st.queue = null; st.decided = new Set(); st.done = false; st.ask = null; hintLive = false; st.origin = null;
    if (to === "code") goBack(to); else location.hash = `view=${to}`;
  }
  // Show another file of the queue (dir: 1 next, -1 previous).
  function showFile(id, dir = 0) {
    st.dir = dir;
    if (location.hash === `#view=review&a=${id}`) openArtifact(id); else location.hash = `view=review&a=${id}`;
  }

  // ---- list -------------------------------------------------------------------------
  // A card: a small live preview (a scaled, sandboxed, click-through frame), then title, Bot, type, version, status.
  function card(a) {
    const b = MB.bot(a.botId);
    const av = b ? MB.avatar(b.color, b.shape, 22) : "";
    return `<button class="rv-item" data-open="${a.id}">
      <span class="rv-thumb" aria-hidden="true">${thumbOf(a)
        // A saved picture when there is one: a live mini page runs the whole page on the phone, for every card.
        ? `<img src="${esc(thumbOf(a))}" alt="" loading="lazy" decoding="async">`
        : `<iframe tabindex="-1" loading="lazy" sandbox="${SANDBOX}" referrerpolicy="no-referrer" src="${rawUrl(a.id, a.currentVersion)}${PAINT}" title=""></iframe>`}</span>
      <span class="rv-item-body">
        <span class="rv-title">${MB.u(a.title)}</span>
        <span class="mb-sub rv-meta"><span class="rv-avatar sm">${av}</span><span>${esc(a.bot || b?.name || "")}</span> · <span>${esc(typeName(a.type))}</span> · v${a.currentVersion}</span>
        <span class="rv-chips">${wf(a.stage)}${chip(a.status)}<span class="mb-sub rv-when">${esc(MB.when(a.updatedAt))}</span></span>
      </span>
    </button>`;
  }

  // A page drawn at 1280 px and shown smaller. CSS zoom makes the browser draw the page at the smaller size itself; a transform
  // scale made it draw a 1280 px layer and shrink that, which on some Windows graphics setups left a second, slightly offset
  // copy of the whole page on screen (Rob's phone photos of the Desktop view). Transform stays as the fallback.
  const ZOOM = !!(window.CSS && CSS.supports && CSS.supports("zoom", "0.5"));
  function shrink(el, s) {
    if (ZOOM) { const z = s === 1 ? "" : String(s); if (el.style.zoom !== z) el.style.zoom = z; if (el.style.transform) el.style.transform = ""; }
    else { const t = s === 1 ? "" : `scale(${s})`; if (el.style.transform !== t) el.style.transform = t; }
  }
  function scaleThumbs() {
    host?.querySelectorAll(".rv-thumb").forEach((t) => {
      const f = t.firstElementChild;
      if (f && f.tagName === "IFRAME" && t.clientWidth) shrink(f, t.clientWidth / 1280);
    });
  }

  function paintList() {
    if (!active() || st.id) return;
    host.dataset.built = "";
    const counts = { pending: pendingCount(), approved: list.filter((a) => a.status === "approved").length, rejected: list.filter((a) => a.status === "rejected").length, all: list.length };
    const shown = list.filter((a) => st.filter === "all" || a.status === st.filter);
    const tabs = FILTERS.map(([k, label]) => `<button class="${st.filter === k ? "on" : ""}" data-filter="${k}">${label}${counts[k] ? ` <span class="rv-count">${counts[k]}</span>` : ""}</button>`).join("");
    let body;
    if (!loaded) body = `<div class="mb-empty">Loading…</div>`;
    else if (!list.length) body = `<div class="mb-empty">Nothing to review yet.<br>When a Bot makes a dashboard, page, plan or logo, it shows up here for your OK.</div>`;
    else if (!shown.length) body = `<div class="mb-empty">${st.filter === "pending" ? "Nothing is waiting for your review." : "Nothing here yet."}<br><button class="mb-btn" data-filter="all">Show all</button></div>`;
    else body = `<div class="rv-grid">${shown.map(card).join("")}</div>`;
    host.innerHTML = `<div class="rv-page"><div class="mb-tabs rv-tabs" role="tablist">${tabs}</div>${body}</div>`;
    scaleThumbs();
  }
  addEventListener("resize", () => { if (active() && !st.id) scaleThumbs(); });

  // ---- detail -----------------------------------------------------------------------
  const ver = () => st.art?.versions.find((v) => v.version === st.v);

  function paintDetail() {
    if (!active() || !st.id) return;
    if (st.done) return paintDone();
    if (!st.art) {
      host.innerHTML = `<div class="rv-page"><button class="mb-btn rv-back" data-back>&larr; <span>${backName()}</span></button><div class="mb-empty">${st.error ? esc(st.error) : "Loading…"}</div></div>`;
      host.dataset.built = "";
      return;
    }
    const file = isFile();
    if (boardish()) return paintBoard();
    if (host.dataset.built !== `${st.art.id}`) {
      host.dataset.built = `${st.art.id}`;
      const dir = st.dir; st.dir = 0;
      host.innerHTML = file ? `<div class="rv-page rv-detail rv-file ${dir > 0 ? "slide-next" : dir < 0 ? "slide-prev" : ""}">
        <div class="rv-top"><button class="mb-btn rv-back" data-back aria-label="${esc(MB.t("Back to {0}", backName()))}">&larr; <span>${esc(backName())}</span></button><div id="rv-head" class="rv-head"></div><div id="rv-queue" class="rv-queue"></div></div>
        <div id="rv-checked" class="rv-checked"></div>
        <div class="rv-tools" id="rv-tools" role="group" aria-label="Review this file"></div>
        <div id="rv-hint"></div>
        <div id="rv-ask"></div>
        <div id="rv-send"></div>
        <div class="rv-bar" id="rv-bar"></div>
        <div id="rv-changes"></div>
        <div class="rv-layout${railOff ? " rail-off" : ""}">
          <div class="rv-stage-wrap" id="rv-stage-wrap"></div>
          <aside class="rv-rail" id="rv-rail" aria-label="Review">
            <div class="rv-rh"><span>Review</span><button type="button" class="k-ibtn rv-fold" data-rail-fold aria-label="${esc(MB.t("Hide panel"))}" title="${esc(MB.t("Hide panel"))}"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M14.5 4.5v15"/></svg></button></div>
            <div class="rv-box"><div class="rv-h">Comments</div><div id="rv-comments"></div></div>
            <div id="rv-actions" class="rv-box rv-actions"></div>
            <details class="more rv-box rv-hist" id="rv-hist"><summary><svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3l5 5-5 5"/></svg><span id="rv-hist-l">Show history</span></summary><div class="more-b"><div id="rv-history" class="rv-history"></div></div></details>
            <div id="rv-del-slot"></div>
          </aside>
          <button type="button" class="rv-strip" data-rail-fold aria-label="${esc(MB.t("Show panel"))}" title="${esc(MB.t("Show panel"))}"><span>${esc(MB.t("Review"))}</span></button>
        </div>
      </div>` : "";
    }
    if (railOff && st.comments.some((c) => !c.closed)) setRail(false, false); // a file with comments shows them
    paintHead(); paintChecked(); paintQueue(); paintTools(); paintHint(); paintAsk(); paintBar(); paintStage(); paintChanged(); paintActions(); paintHistory(); paintComments();
  }

  // ---- a board (and a sheet): one screen on every device (docs/ui-controls.md) ---------------------------------
  // Top bar: back, title, Desktop/Phone, version, Comments, More, Approve. The board fills the rest. Comments are a side
  // panel on a laptop and a half sheet on a phone. Everything you type goes in one composer at the bottom.
  const KIND_NAME = { dashboard: "Dashboard", whiteboard: "Whiteboard", canvas: "Design" };
  const kindLabel = (t) => KIND_NAME[t] || "Design board";
  const boardCs = () => st.comments.filter((c) => c.version <= st.v);
  const openCount = () => boardCs().filter((c) => !c.closed).length + st.drafts.filter((d) => d.text).length;
  const SV = (d, w = 16) => `<svg viewBox="0 0 24 24" width="${w}" height="${w}" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const BI = {
    back: '<path d="M15 18l-6-6 6-6"/>', more: '<circle cx="5" cy="12" r="1.3" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.3" fill="currentColor" stroke="none"/><circle cx="19" cy="12" r="1.3" fill="currentColor" stroke="none"/>',
    cmt: '<path d="M5 5.5h14a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-7l-4.5 3.5V16.5H5A1.5 1.5 0 0 1 3.5 15V7A1.5 1.5 0 0 1 5 5.5z"/>',
    pin: '<path d="M12 21s-6.5-5.6-6.5-11A6.5 6.5 0 0 1 18.5 10c0 5.4-6.5 11-6.5 11z"/><path d="M10 10h4M12 8v4"/>',
    ok: '<path d="M5 12.5l4.5 4.5L19 7.5"/>', x: '<path d="M6 6l12 12M18 6L6 18"/>', up: '<path d="M12 19V5M6 11l6-6 6 6"/>', right: '<path d="M9 6l6 6-6 6"/>',
  };
  const botName = () => st.art?.bot || "the Bot";
  // Can this version still be decided? Only the latest one, while it waits for you.
  const canPin = () => !!st.art && st.v === st.art.currentVersion && st.art.status !== "rejected";
  const canDecide = () => { const a = st.art, v = ver(); return !!a && !!v && st.v === a.currentVersion && a.status === "pending" && !v.decision; };
  let boardRO = null;
  function paintBoard() {
    const a = st.art, sheet = isSheet();
    if (st.panel == null) st.panel = false; // the panel opens only when the comment button is pressed
    const key = `${a.id}|bv${sheet ? "|sheet" : ""}`;
    if (host.dataset.built !== key) {
      host.dataset.built = key;
      boardRO?.disconnect(); boardRO = null;
      const back = backName();
      host.innerHTML = `<div class="rv-page rv-detail rv-board bv${sheet ? " rv-sheetp" : ""}">
        <div class="bv-top">
          <button class="k-btn quiet bv-back" data-back aria-label="${esc(MB.t("Back to {0}", back))}">${SV(BI.back)}<span>${esc(back)}</span></button><span class="k-sep bv-lap"></span>
          <div id="rv-head" class="bv-head"></div>
          <div class="bv-row2"><div id="rv-bar" class="bv-bar"></div><div id="bv-decide" class="bv-decide"></div></div>
          <button class="k-btn bv-cbtn" data-rb-panel aria-expanded="false" aria-label="Comments" title="Comments">${SV(BI.cmt)}<span class="k-count" id="rb-n"></span></button>
          <button class="k-ibtn bv-more" data-rb-menu aria-haspopup="menu" aria-expanded="false" aria-label="More" title="More">${SV(BI.more)}</button>
        </div>
        <div class="bv-main">
          <div class="rv-stage-wrap bv-stage" id="rv-stage-wrap"></div>
          <aside class="bv-panel" id="rv-rail" aria-label="Comments">
            <div class="bv-ph"><b>Comments</b><div class="k-tabs" id="bv-tabs" role="tablist"></div><span class="grow"></span><button class="k-ibtn" data-rb-panel aria-label="Close comments">${SV(BI.x)}</button></div>
            <div id="rv-actions" class="bv-status"></div><div id="rv-comments" class="bv-list"></div><div id="bv-pfoot" class="bv-pfoot"></div>
          </aside>
          <button type="button" class="bv-strip" data-rb-panel aria-label="${esc(MB.t("Comments"))}" title="${esc(MB.t("Comments"))}"><span>${esc(MB.t("Comments"))}</span></button>
        </div>
        <div class="bv-dock" id="bv-dock"></div>
      </div>`;
      const w = $id("rv-stage-wrap");
      if (w && typeof ResizeObserver !== "undefined") { boardRO = new ResizeObserver(fitSoon); boardRO.observe(w); }
    }
    paintHead(); paintBar(); paintDecide(); paintComposer(); paintPanel();
    paintStage();
  }
  function paintDecide() {
    const el = $id("bv-decide"); if (!el) return;
    el.innerHTML = canDecide() ? `<button class="k-btn primary" data-act="approve" ${st.busy ? "disabled" : ""}>${SV(BI.ok)}Approve</button>` : "";
  }
  // The ⋯ menu: the rare and final things live here (Reject, Delete), red and last.
  function openBoardMenu(btn) {
    const a = st.art, v = ver(), d = v?.decision, latest = st.v === a.currentVersion;
    const canReject = latest && a.status !== "rejected" && (!d || d === "approved") && !kitEditing();
    const items = [{ label: "Open in a new tab", icon: "ext", href: rawUrl(a.id, st.v) }];
    if (MB.exportMenu) items.push({ label: MB.exportLabel() + "…", icon: "down", onClick: () => MB.exportMenu(btn, a.id, st.v) });
    else if (isSheet()) items.push({ label: "Download CSV", icon: "csv", onClick: downloadCsv });
    else if (isFile()) items.push({ label: "Download", icon: "ext", href: `${rawUrl(a.id, st.v)}?raw=1`, attrs: `download="${esc(downloadName())}"` });
    if (isFile() && !isSheet() && pagedHere() && st.v > 1 && st.pv?.diff) items.push({ label: "Compare with the last version", icon: "eye", onClick: showChanges });
    if (!isSheet() && !isFile()) items.push({ label: st.hidePins ? "Show comment pins" : "Hide comment pins", icon: st.hidePins ? "eye" : "eyeoff", onClick: () => { st.hidePins = !st.hidePins; paintPins(); } });
    if (isSheet() && ["csv", "tsv"].includes(ver()?.format)) items.push({ label: "Download Excel", icon: "csv", href: `/api/artifacts/${a.id}/sheet.xlsx`, attrs: "download" });
    if (!isSheet() && a.archived) items.push({ label: "Bring back from the archive", icon: "restore", onClick: () => archiveArt(false) });
    else if (!isSheet() && a.status !== "pending" && !kitEditing()) items.push({ label: "Archive", icon: "archive", onClick: () => archiveArt(true) });
    if (a.status === "rejected" && latest) items.push({ label: "Restore", icon: "restore", onClick: reopenArt });
    if (typeof MB !== "undefined" && MB.makeReal?.can(a) && latest) items.push({ label: "Make it real…", icon: "ext", onClick: () => MB.makeReal.open(a, v) });
    items.push("-");
    if (canReject && !isSheet()) items.push({ label: "Reject this version", icon: "ban", danger: true, onClick: askReject });
    if (!kitEditing()) items.push({ label: `Delete ${what()}…`, icon: "trash", danger: true, attrs: "data-del", onClick: askDelete });
    MB.menu(btn, items, { label: "More", title: MB.narrow() ? `${a.title} · version ${st.v}` : "" });
  }
  function askReject() {
    const n = st.drafts.filter((d) => d.text).length;
    MB.dialog({ title: "Reject this version?",
      body: `<label class="mb-sub" for="bv-why">Why? A line is enough. ${esc(botName())} reads it at its next task.</label>
        <textarea id="bv-why" class="k-field" rows="3" maxlength="2000" data-mic style="margin-top:.5rem"></textarea>${n ? `<p class="mb-sub">${n} comment${n === 1 ? "" : "s"} not sent will be dropped.</p>` : ""}`,
      actions: [{ label: "Cancel" }, { label: "Reject", kind: "danger", onClick: (el) => { st.text = el.querySelector("#bv-why")?.value || ""; decide("reject"); } }] });
  }
  function askDelete() {
    const a = st.art;
    MB.dialog({ title: `Delete ${a.title}?`, body: `<p class="mb-sub" style="margin:0">It goes to the Trash for 30 days. ${esc(a.bot || "The Bot")} is not told.</p>`,
      actions: [{ label: "Cancel" }, { label: "Delete", kind: "danger", onClick: () => { deleteArtifact(); } }] });
  }
  // The composer: one box for everything you say about the board. With a pin placed it writes that comment.
  function paintComposer() {
    const el = $id("bv-dock"); if (!el || !st.art) return;
    const editing = st.drafts.find((d) => d.editing), ready = st.drafts.filter((d) => d.text).length, bot = esc(botName());
    if (editing) {
      const n = pinsFor().find((p) => p.draft && p.di === st.drafts.indexOf(editing))?.n || "";
      const keep = $id("rv-pintext")?.value ?? editing.text ?? "";
      el.innerHTML = `<div class="bv-comp"><div class="bv-chead"><span class="k-pin sm draft">${n}</span><span class="grow mb-sub">${editing.whole ? `A comment on the whole ${what()}` : "New comment here"}</span><button class="k-btn sm quiet" data-pdel>Cancel</button></div>
        <div class="bv-crow"><textarea id="rv-pintext" class="k-field bv-input" data-mic rows="1" maxlength="${MAX_COMMENT}" placeholder="Your comment" aria-label="Your comment">${esc(keep)}</textarea><button class="k-btn primary" data-pok>Add</button></div></div>`;
      el.dataset.sig = "";
      grow($id("rv-pintext")); $id("rv-pintext")?.focus({ preventScroll: true });
      return;
    }
    const keep = $id("bv-text")?.value ?? st.text ?? "", hasText = !!keep.trim();
    const ph = MB.narrow() ? (ready ? "Add a note" : canDecide() ? "What to change?" : `Ask ${bot}`) : canDecide() ? `Tell ${bot} what to change` : `Ask ${bot} about this ${what()}`;
    // On a version that waits for you, sending is a verdict, so the button says so. Otherwise it is a plain send arrow.
    const verdict = canDecide();
    const send = verdict ? `<button class="k-btn ${ready || hasText ? "primary" : ""}" data-bvsend aria-label="Ask for changes" ${st.busy ? "disabled" : ""}><span class="bv-long">Ask for changes</span><span class="bv-short" aria-hidden="true">Send</span>${ready ? ` <span class="k-count">${ready}</span>` : ""}</button>`
      : ready ? `<button class="k-btn primary" data-bvsend ${st.busy ? "disabled" : ""}>Send ${ready}</button>`
      : `<button class="k-send ${hasText ? "ready" : ""}" data-bvsend aria-label="Send to ${bot}" title="Send to ${bot}" ${st.busy ? "disabled" : ""}>${SV(BI.up)}</button>`;
    const sig = JSON.stringify([st.cmode, cardOnly(), canPin(), verdict, ready, hasText, st.busy, ph]);
    if (el.dataset.sig === sig && $id("bv-text")) return; // nothing changed: keep the box, its focus and the phone keyboard
    el.dataset.sig = sig;
    el.innerHTML = `<div class="bv-comp">${st.cmode ? `<div class="bv-chead"><span class="grow mb-sub">${cardOnly() ? "This kind of file is commented on as a whole." : `Tap the spot on the ${what()} you want to comment on.`}</span><button class="k-btn sm quiet" data-cmt>Cancel</button></div>` : ""}
      <div class="bv-crow">${canPin() ? `<button class="k-ibtn ring" data-cmt aria-pressed="${!!st.cmode}" aria-label="Pin a comment to a spot" title="Pin a comment to a spot">${SV(BI.pin)}</button>` : ""}
      <textarea id="bv-text" class="k-field bv-input" data-mic rows="1" maxlength="2000" placeholder="${ph}" aria-label="${ph}">${esc(keep)}</textarea>${send}</div></div>`;
    grow($id("bv-text"));
  }
  // A text box grows with what you write, up to six lines, then scrolls inside.
  function grow(t) { if (!t) return; t.style.height = "auto"; const lh = parseFloat(getComputedStyle(t).lineHeight) || 20; t.style.height = `${Math.min(t.scrollHeight + 2, lh * 6 + 14)}px`; }
  // Send: on a version that waits for you it is "Ask for changes" (with the pins); otherwise the pins go as comments and the words go to the Bot's chat.
  async function sendAll() {
    if (st.busy) return;
    const text = ($id("bv-text")?.value || "").trim(), pins = st.drafts.filter((d) => d.text);
    if (!text && !pins.length) { $id("bv-text")?.focus(); return; }
    if (canDecide()) { st.text = text; await decide("changes"); return; }
    if (pins.length) await sendComments();
    if (text) await sendChat(text);
  }
  async function sendChat(text) {
    const a = st.art;
    st.busy = true; paintComposer();
    try {
      await MB.api("POST", `/api/bots/${a.botId}/messages`, {
        text: `About \u201c${a.title}\u201d\n${text}`, kind: "change",
        forBot: `About the ${what()} "${a.title}" (artifact #${a.id}, version ${st.v}): ${text}\n\nIf this asks for a change, publish it as a new version with \`botctl artifact publish --id ${a.id}\` so I can review it. If it is a question, just answer.`,
      });
      MB.toast(`Sent to ${a.bot || "the Bot"}. The answer comes in its chat.`); st.text = ""; const t = $id("bv-text"); if (t) t.value = "";
    } catch (e) { MB.toast(e.message || "Couldn't send that."); }
    st.busy = false; paintComposer();
  }
  // The decision and what is waiting on it, at the top of the panel. Quiet when there is nothing to say.
  function paintStatus() {
    const a = st.art, v = ver(), box = $id("rv-actions");
    if (!box || !v) return;
    const cur = st.v === a.currentVersion;
    let html = "";
    if (v.decision) {
      const label = { approved: "You approved this version", changes: "You asked for changes", rejected: "You rejected this version" }[v.decision] || "Decided";
      html = `<div class="bv-decided">${esc(label)} <span class="mb-sub">· ${esc(MB.when(v.decidedAt))}</span></div>${v.comment ? `<div class="bv-said">${esc(v.comment)}</div>` : ""}
        ${cur && v.decision === "changes" ? `<div class="mb-sub">Waiting for ${esc(a.bot)} to publish a new version.</div>` : ""}`;
    } else if (!cur) {
      html = `<div class="bv-decided">An older version</div><div class="mb-sub">Only the latest version (v${a.currentVersion}) can be decided.</div><div><button class="k-btn sm" data-latest>Show the latest</button></div>`;
    }
    if (a.status === "rejected" && cur) html += `<div><button class="k-btn sm" data-reopen ${st.busy ? "disabled" : ""}>Restore</button></div>`;
    if (html) html = `<div class="bv-sbox">${html}</div>`;
    if (v.note) html += `<details class="bv-fold"${st.foldOpen ? " open" : ""}><summary>${SV(BI.right, 14)}What changed in version ${st.v}</summary><p>${MB.u(noteOf(v.note))}</p></details>`;
    box.innerHTML = html; box.hidden = !html;
  }
  // The panel: Open and Done tabs, the comments not sent yet on top, then one row per comment with the Bot's answer.
  function paintPanel() {
    paintStatus();
    const el = $id("rv-comments"); if (!el) return;
    const here = new Map(pinsFor().filter((c) => !c.draft).map((c) => [c.id, c]));
    const all = boardCs(), openL = all.filter((c) => !c.closed), done = all.filter((c) => c.closed);
    if (st.ctab !== "done") st.ctab = "open";
    const list = st.ctab === "done" ? done : openL;
    const b = MB.bot(st.art.botId), face = b ? MB.avatar(b.color, b.shape, 14) : "";
    const row = (c) => {
      const p = here.get(c.id), sel = p && st.openPin === p.key;
      const attrs = p ? `data-pin="${p.key}"` : `data-cview="${esc(c.view)}" data-cid="${c.id}"`;
      const away = !p && c.view !== st.mode ? `<span class="bv-tag">${esc(viewTag(c.view))}</span>` : "";
      return `<div class="bv-c ${sel ? "sel" : ""} ${c.version < st.v ? "old" : ""}">
        <button class="bv-cmain" ${attrs} aria-expanded="${!!sel}"><span class="k-pin sm ${c.version < st.v ? "old" : ""} ${p ? "" : "away"}">${p ? p.n : SV(BI.cmt, 11)}</span>
          <span class="bv-cb"><span class="bv-meta"><b>You</b><span>${esc(MB.when(c.createdAt))}</span>${away}${c.version < st.v ? `<span class="bv-tag">v${c.version}</span>` : ""}${c.x == null ? `<span class="bv-tag">Whole ${what()}</span>` : ""}</span>
          <span class="bv-ct">${MB.u(c.text)}</span></span></button>
        ${c.reply ? `<div class="bv-reply ${sel ? "" : "clamp"}"><span class="bv-meta">${face}<b>${esc(st.art.bot || "Bot")}</b></span><span class="bv-rt">${MB.u(MB.plainSrc(c.reply, true))}</span></div>` : sel ? `<div class="bv-reply"><span class="mb-sub">${esc(botName())} hasn't answered yet.</span></div>` : ""}
        ${sel ? `<div class="bv-cacts"><button class="k-btn sm quiet" data-cclose="${c.id}" data-closed="${c.closed ? 1 : 0}">${SV(c.closed ? BI.cmt : BI.ok, 14)}${c.closed ? "Open again" : "Mark as done"}</button></div>` : ""}</div>`;
    };
    const drafts = pinsFor().filter((p) => p.draft && p.text);
    const draftRow = (p) => `<div class="bv-c draft"><div class="bv-cmain"><span class="k-pin sm draft">${p.n}</span><span class="bv-cb"><span class="bv-meta"><b>You</b><span class="bv-tag">Not sent</span></span><span class="bv-ct">${MB.u(p.text)}</span></span></div>
      <div class="bv-cacts"><button class="k-btn sm quiet" data-dremove="${p.di}">Remove</button></div></div>`;
    const empty = st.ctab === "done" ? "Nothing is marked as done." : cardOnly() ? `No comments yet. Write one in the box below.` : `No comments yet. Press the pin button, then tap a spot on the ${what()}.`;
    el.innerHTML = (drafts.length && st.ctab === "open" ? `<div class="bv-grp">Not sent yet</div>${drafts.map(draftRow).join("")}${list.length ? `<div class="bv-grp">Sent</div>` : ""}` : "")
      + (list.length ? list.map(row).join("") : drafts.length && st.ctab === "open" ? "" : `<p class="mb-sub bv-none">${empty}</p>`);
    const tabs = $id("bv-tabs");
    if (tabs) tabs.innerHTML = `<button role="tab" data-ctab="open" class="${st.ctab === "open" ? "on" : ""}" aria-selected="${st.ctab === "open"}">Open <span class="n">${openL.length + drafts.length}</span></button><button role="tab" data-ctab="done" class="${st.ctab === "done" ? "on" : ""}" aria-selected="${st.ctab === "done"}">Done <span class="n">${done.length}</span></button>`;
    const foot = $id("bv-pfoot");
    if (foot) foot.innerHTML = ""; // the one Send is in the composer; the panel only lists what is not sent yet
    if (foot) foot.hidden = true;
    const n = openCount();
    const nEl = $id("rb-n"); if (nEl) nEl.textContent = n ? String(n) : "";
    const open = !!st.panel;
    document.querySelector(".bv")?.classList.toggle("panel-open", open);
    document.querySelectorAll(".bv-cbtn").forEach((x) => x.setAttribute("aria-expanded", String(open)));
  }

  // ---- the four board tools, in this order on every board: Comment, Approve, Ask for changes, Reject ----
  const IC = {
    cmt: '<path d="M5 5.5h14a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-7l-4.5 3.5V16.5H5A1.5 1.5 0 0 1 3.5 15V7A1.5 1.5 0 0 1 5 5.5z"/>',
    ok: '<path d="M5 12.5l4.5 4.5L19 7.5"/>', edit: '<path d="M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4"/>', x: '<path d="M6 6l12 12M18 6L6 18"/>',
  };
  const ic = (d) => `<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  function paintTools() {
    const a = st.art, v = ver(), el = $id("rv-tools");
    if (!el || !v) return;
    const latest = st.v === a.currentVersion, d = v.decision, rejected = a.status === "rejected";
    const can = latest && !rejected && !st.busy;
    el.innerHTML = `<button class="rv-tb ${st.cmode ? "on" : ""}" data-cmt aria-pressed="${st.cmode}" ${rejected ? "disabled" : ""}>${ic(IC.cmt)}<span>Comment</span></button>
      <button class="rv-tb ${d === "approved" ? "done" : "yes"}" data-act="approve" ${can && !d ? "" : "disabled"}>${ic(IC.ok)}<span>${d === "approved" ? "Approved" : "Approve"}</span></button>
      <button class="rv-tb ${st.ask === "changes" ? "on" : ""}" data-act="changes" ${can && (!d || d === "approved") ? "" : "disabled"}>${ic(IC.edit)}<span>Ask for changes</span></button>
      <button class="rv-tb no ${st.ask === "reject" ? "on" : ""}" data-act="reject" ${can && (!d || d === "approved") ? "" : "disabled"}>${ic(IC.x)}<span>Reject</span></button>`;
    paintSend();
  }
  // A file that the page can't draw (PDF, Office files...) is a card: it takes a comment on the whole file only.
  const cardOnly = () => isFile() && ["card", "loading"].includes(fileKind(ver()));
  function paintSend() {
    if (boardish()) { paintComposer(); paintPanel(); return; }
    const el = $id("rv-send"); if (!el) return;
    const n = st.drafts.filter((d) => d.text).length;
    el.innerHTML = !n && !st.cmode ? "" : `<div class="rv-sendbar">${n
      ? `<span>${n} comment${n === 1 ? "" : "s"} ready. They go to ${esc(st.art.bot || "the Bot")} together, as one note.</span><button class="mb-btn primary" data-csend ${st.busy ? "disabled" : ""}>Send ${n} comment${n === 1 ? "" : "s"}</button>`
      : `<span>${cardOnly() ? "This kind of file is commented on as a whole." : "Tap the spot you want to comment on."}</span><button class="mb-btn" data-cwhole>Comment on the whole ${what()}</button>`}</div>`;
  }

  // Pins of this view: this version's in blue, older versions' greyed (never moved), then the drafts.
  function pinsFor() {
    // A board shows the pins of its Desktop or Phone view; a file shows the pins of all its pages (each page has its own layer).
    const saved = st.comments.filter((c) => (isFile() || c.view === st.mode) && c.version <= st.v);
    const all = saved.map((c, i) => ({ ...c, key: `c${c.id}`, n: i + 1, old: c.version < st.v }));
    st.drafts.forEach((d, i) => all.push({ ...d, view: d.view || st.mode, key: `d${i}`, n: saved.length + i + 1, draft: true, di: i }));
    return all;
  }
  // ---- Pins follow the page ----------------------------------------------------------------------------------------
  // A board or page file is drawn in a frame that scrolls (the page itself, or a panel inside it). The page tells the app how far it is
  // scrolled and how big its content is (the report the server adds in safe_paint). A pin is stored as a share of the CONTENT
  // (x of its width, y of its height), so it is drawn from where that spot is now: it moves with the content and is hidden while the spot is
  // out of view. Without a report (a page with no height report, or a file the app draws itself) the share is of the frame, as before.
  st.vm = null;
  // Pins saved before this build first started are a share of the visible frame (drawn as they always were); later ones are a share of the page.
  // The server records that moment once (setting page_pins_from). Until it is read, saved pins are drawn the old way.
  let pinsFrom = Infinity;
  MB.api("GET", "/api/settings").then((s) => { const n = +s?.page_pins_from; if (n > 0) { pinsFrom = n; if (active() && st.art) paintPins(); } }).catch(() => {});
  const pageAnchored = (c) => !!c.draft || (c.createdAt || 0) >= pinsFrom;
  const frameOf = (layer) => layer?.parentElement?.querySelector?.("iframe") || null;
  const vmOf = (layer) => { const f = frameOf(layer); return f && st.vm && st.vm.win === f.contentWindow ? st.vm : null; };
  const cw_ = (vm) => Math.max(vm.sw, vm.iw), ch_ = (vm) => Math.max(vm.sh, vm.ih);
  // The page's own box inside the pin layer (the layer can be a few px larger than the frame: the phone's rim).
  function geo(layer) {
    const f = frameOf(layer), L = layer.getBoundingClientRect(), F = f?.getBoundingClientRect();
    if (!F || !L.width || !L.height) return { ox: 0, oy: 0, fw: 1, fh: 1 };
    return { ox: (F.left - L.left) / L.width, oy: (F.top - L.top) / L.height, fw: F.width / L.width, fh: F.height / L.height };
  }
  // Where a stored pin is on the layer right now, as a share of the layer (0 to 1), and whether that is out of view.
  function anchor(c, vm, layer) {
    if (!vm || !pageAnchored(c)) return { x: c.x, y: c.y, off: false };
    const g = geo(layer), u = (c.x * cw_(vm) - vm.sx) / vm.iw, w = (c.y * ch_(vm) - vm.sy) / vm.ih;
    return { x: g.ox + u * g.fw, y: g.oy + w * g.fh, off: u < -0.005 || u > 1.005 || w < -0.005 || w > 1.005 };
  }
  // A tap at (ux, uy) on the layer (shares of the layer) -> the share of the content to store.
  function toContent(ux, uy, vm, layer) {
    if (!vm) return { x: ux, y: uy };
    const g = geo(layer), cl = (v) => Math.min(0.995, Math.max(0.005, v));
    const u = (ux - g.ox) / g.fw, w = (uy - g.oy) / g.fh;
    return { x: cl((vm.sx + u * vm.iw) / cw_(vm)), y: cl((vm.sy + w * vm.ih) / ch_(vm)) };
  }
  const pct = (v) => (v * 100).toFixed(2);
  // Move the pins (and open bubbles) already on screen to where their spots are now. No rebuild: a pin being tapped stays the same element.
  function placePins(layer) {
    const vm = vmOf(layer); if (!layer) return;
    const by = new Map(pinsFor().map((c) => [c.key, c]));
    for (const el of layer.querySelectorAll("[data-pin], .rv-pbub[data-for]")) {
      const c = by.get(el.dataset.pin || el.dataset.for); if (!c || c.x == null || c.y == null) continue;
      const a = anchor(c, vm, layer);
      el.hidden = a.off;
      if (el.classList.contains("rv-pbub")) {
        const side = a.x > 0.6 ? `right:${pct(1 - a.x)}%;left:auto` : `left:${pct(a.x)}%;right:auto`;
        el.style.cssText = `${side};top:calc(${pct(a.y)}% + 8px)`; el.hidden = a.off;
      } else { el.style.left = `${pct(a.x)}%`; el.style.top = `${pct(a.y)}%`; }
    }
  }
  let pinRaf = 0;
  const placeAll = () => { if (!pinRaf) pinRaf = requestAnimationFrame(() => { pinRaf = 0; document.querySelectorAll("#rv-stage-wrap .rv-pins").forEach(placePins); }); };
  addEventListener("message", (e) => {
    const d = e.data;
    if (!d || d.mb !== "view" || !active()) return;
    const f = document.getElementById("rv-iframe");
    if (!f || f.contentWindow !== e.source) return;
    const n = (v, min) => (Number.isFinite(+v) ? Math.max(min, +v) : min);
    const vm = { win: e.source, sx: n(d.sx, 0), sy: n(d.sy, 0), sw: n(d.sw, 1), sh: n(d.sh, 1), iw: n(d.iw, 1), ih: n(d.ih, 1) };
    const old = st.vm;
    st.vm = vm;
    // The first report, or the content's size changing, redraws the pins; a scroll only moves them.
    if (!old || old.win !== vm.win) paintPins(); else placeAll();
  });
  // While the pin button is on, the pin layer covers the page, so a wheel or a drag on it scrolls the page inside the frame (it would
  // otherwise be stuck behind the layer). A tap with no drag still places a pin.
  // Only when this frame has reported, scrolls inside, and is not drawn at full height: otherwise the column scrolls and the event is left alone.
  const pageScrolls = (layer) => { const vm = vmOf(layer), f = frameOf(layer); return !!vm && f?.getAttribute("scrolling") !== "no" && (vm.sh > vm.ih + 2 || vm.sw > vm.iw + 2); };
  function forwardScroll(layer) {
    if (layer.dataset.fwd) return; layer.dataset.fwd = "1";
    const send = (x, y) => { const f = frameOf(layer); try { f?.contentWindow?.postMessage({ mb: "scrollBy", x, y }, "*"); } catch { /* the page is gone */ } };
    layer.addEventListener("wheel", (e) => { if (!pageScrolls(layer) || e.ctrlKey) return; const k = e.deltaMode === 2 ? 600 : e.deltaMode === 1 ? 16 : 1; send(e.deltaX * k, e.deltaY * k); e.preventDefault(); }, { passive: false });
    let t0 = null;
    layer.addEventListener("touchstart", (e) => { t0 = e.touches.length === 1 ? { x: e.touches[0].clientX, y: e.touches[0].clientY, moved: false } : null; }, { passive: true });
    layer.addEventListener("touchmove", (e) => {
      if (!t0 || !pageScrolls(layer) || !e.touches[0]) return;
      const dx = t0.x - e.touches[0].clientX, dy = t0.y - e.touches[0].clientY;
      if (!t0.moved && Math.hypot(dx, dy) < 8) return;
      t0.moved = true; const r = layer.getBoundingClientRect(), f = frameOf(layer), vm = vmOf(layer);
      const k = vm ? vm.iw / r.width : 1; // the frame may be drawn smaller than its page
      send(dx * k, dy * k); t0.x = e.touches[0].clientX; t0.y = e.touches[0].clientY; e.preventDefault();
    }, { passive: false });
    layer.addEventListener("touchend", (e) => { if (t0?.moved) layer._swallow = Date.now(); t0 = null; }, { passive: true });
  }
  function paintPins() {
    if (isSheet()) return paintSheetPins();
    const layers = [...document.querySelectorAll("#rv-stage-wrap .rv-pins")];
    if (!layers.length) return;
    const all = pinsFor();
    for (const layer of layers) paintLayer(layer, all.filter((c) => c.view === layerView(layer)));
    document.getElementById("rv-pintext")?.focus();
  }
  // The view a pin layer stands for: a page of a file ("p3") or the board's current view.
  const layerView = (layer) => (layer.dataset.page ? `p${layer.dataset.page}` : st.mode);
  function paintLayer(layer, inView) {
    layer.classList.toggle("on", st.cmode);
    if (st.cmode && frameOf(layer)) forwardScroll(layer);
    const vm = vmOf(layer);
    const pins = inView.filter((c) => c.x != null && c.y != null && !c.closed); // closed ones fold away
    const pos = (c) => { const a = anchor(c, vm, layer); return `left:${pct(a.x)}%;top:${pct(a.y)}%`; };
    const hid = (c) => (anchor(c, vm, layer).off ? " hidden" : "");
    const bub = (c) => {
      const a = anchor(c, vm, layer);
      const side = a.x > 0.6 ? `right:${pct(1 - a.x)}%` : `left:${pct(a.x)}%`;
      const at = `${side};top:calc(${pct(a.y)}% + 8px)`;
      if (c.draft && c.editing) return `<div class="rv-pbub" data-for="${c.key}" style="${at}"><textarea id="rv-pintext" data-mic maxlength="${MAX_COMMENT}" rows="3" placeholder="Your comment">${esc(c.text || "")}</textarea>
        <div class="rv-btns"><button class="mb-btn" data-pdel>Remove</button><button class="mb-btn primary" data-pok>Add</button></div></div>`;
      if (st.openPin !== c.key) return "";
      return `<div class="rv-pbub" data-for="${c.key}" style="${at}"><div class="rv-pyou">${MB.u(c.text)}</div>${c.draft ? `<div class="mb-sub">Not sent yet.</div>` : c.reply ? `<div class="rv-prep"><b>${esc(st.art.bot || "Bot")}</b> ${MB.u(MB.plainSrc(c.reply, true))}</div>` : `<div class="mb-sub">${esc(st.art.bot || "The Bot")} hasn't answered yet.</div>`}${c.old ? `<div class="mb-sub">On v${c.version}</div>` : ""}</div>`;
    };
    if (boardish()) {
      const show = pins.filter((c) => c.draft || !st.hidePins);
      layer.innerHTML = show.map((c) => `<button class="rv-pin k-pin ${c.draft ? "draft" : ""} ${c.old ? "old" : ""} ${st.openPin === c.key ? "sel" : ""}" style="${pos(c)}" data-pin="${c.key}" aria-label="Comment ${c.n}"${hid(c)}>${c.n}</button>`).join("");
      return;
    }
    layer.innerHTML = pins.map((c) => `<button class="rv-pin ${c.draft ? "draft" : ""} ${c.old ? "old" : ""}" style="${pos(c)}" data-pin="${c.key}" aria-label="Comment ${c.n}"${hid(c)}>${c.n}</button>`).join("") + pins.map(bub).join("");
  }
  // Every comment, on every view, with a small tag; pins stay per view. One on the other view opens that view.
  const viewTag = (v) => v === "desktop" ? "Desktop" : v === "phone" ? "Phone" : /^p\d+$/.test(v) ? `Page ${v.slice(1)}` : v;
  function paintComments() {
    if (boardish()) return paintPanel();
    const el = $id("rv-comments"); if (!el) return;
    const here = new Map(pinsFor().filter((c) => !c.draft).map((c) => [c.id, c]));
    const all = st.comments.filter((c) => c.version <= st.v);
    el.innerHTML = all.length ? all.map((c) => {
      const p = here.get(c.id), old = c.version < st.v;
      return `<div class="rv-cmt ${old ? "old" : ""} ${p ? "" : "away"}"><button class="rv-cmain" ${p ? `data-pin="${p.key}"` : `data-cview="${esc(c.view)}" data-cid="${c.id}"`}><span class="rv-cn">${p ? p.n : "·"}</span><span class="grow"><span>${MB.u(c.text)}</span>
        ${c.reply ? `<span class="rv-creply"><b>${esc(st.art.bot || "Bot")}</b> ${MB.u(MB.plainSrc(c.reply, true))}</span>` : `<span class="mb-sub">Waiting for an answer</span>`}
        <span class="mb-sub"><span class="rv-vtag">${esc(viewTag(c.view))}</span> v${c.version}${c.x == null ? ` · whole ${what()}` : ""} · ${esc(MB.when(c.createdAt))}${c.closed ? " · Done" : ""}</span></span></button>
        <button class="rv-cdone" data-cclose="${c.id}" data-closed="${c.closed ? 1 : 0}">${c.closed ? "Open again" : "Done"}</button></div>`;
    }).join("") : `<p class="mb-sub">No comments yet. Press Comment, then tap a spot on the ${what()}.</p>`;
  }
  // Add what was typed for the pin just placed. On a board the pin button turns off again; on a file it stays on.
  function addDraftText() {
    const d = st.drafts.find((x) => x.editing), v = ($id("rv-pintext")?.value || "").trim();
    if (!d || !v) { $id("rv-pintext")?.focus(); return; }
    d.text = v.slice(0, MAX_COMMENT); d.editing = false; st.openPin = null;
    if (boardish()) st.cmode = false;
    paintPins(); paintSend(); paintWhole();
  }
  function addDraftAt(e, layer) {
    if (st.drafts.some((d) => d.editing)) return;
    const view = layerView(layer), other = st.drafts.find((d) => d.text && (d.view || st.mode) !== view);
    if (other) { MB.toast(`Your other comments are on ${viewTag(other.view || st.mode).toLowerCase()}. Send them first, then comment here.`); return; }
    const r = layer.getBoundingClientRect();
    if (layer._swallow && Date.now() - layer._swallow < 400) return; // the end of a drag that scrolled the page, not a tap
    const ux = Math.min(0.995, Math.max(0.005, (e.clientX - r.left) / r.width)), uy = Math.min(0.995, Math.max(0.005, (e.clientY - r.top) / r.height));
    // A page that reports its size (the board frame) is waited for, at most 2.5 s after it loaded; a frame without the report (a book page) is pinned as a share of the frame.
    if (frameOf(layer) && !vmOf(layer) && /paint=safe/.test(frameOf(layer).getAttribute("src") || "") && Date.now() - (st.frameAt || 0) < 2500) { MB.toast("The page is still loading. Try again in a moment."); return; }
    const { x, y } = toContent(ux, uy, vmOf(layer), layer); // a spot on the page, not on the screen
    st.drafts.push({ x, y, view, text: "", editing: true }); paintPins(); paintSend();
  }
  async function sendComments() {
    const ready = st.drafts.filter((d) => d.text);
    if (!ready.length) return;
    st.busy = true; paintSend();
    try {
      const r = await MB.api("POST", `/api/artifacts/${st.art.id}/comments`, { version: st.v, view: ready[0].view || st.mode, comments: ready.map((d) => ({ x: d.x, y: d.y, text: d.text })) });
      st.comments = r.comments || st.comments; st.drafts = []; st.cmode = false; st.openPin = null;
      MB.toast(`Sent to ${st.art.bot || "the Bot"}.`);
    } catch (e) { MB.toast(e.message || "Couldn't send the comments."); }
    st.busy = false; paintTools(); paintPins(); paintComments();
  }

  function paintHead() {
    if (isFile() && !boardish()) return paintHeadFile();
    const a = st.art, b = MB.bot(a.botId);
    if (boardish()) {
      const status = st.v === a.currentVersion ? a.status : (ver()?.decision || "superseded");
      const [label, cls] = STATUS[status] || [status, ""];
      $id("rv-head").innerHTML = `<span class="bv-face">${b ? MB.avatar(b.color, b.shape, 26) : ""}</span><div class="bv-tb"><span class="bv-title" translate="no" title="${esc(a.title)}">${esc(a.title)}</span>
        <span class="bv-sub"><span class="bv-lap"><span>${esc(a.bot || b?.name || "")}</span> · <span>${esc(fileLabel())}</span> · </span><span class="bv-ph-only"><span>${esc(a.bot || b?.name || "")}</span> · </span>${ver()?.stage === "wireframe" ? `<span class="bv-tag rv-wire">Wireframe</span> ` : ""}<span class="bv-st ${cls}" data-status="${esc(status)}">${esc(label)}</span>${a.archived ? " · Archived" : ""}</span></div>`;
      return;
    }
    $id("rv-head").innerHTML = `<div class="rb-title"><span class="rv-avatar sm">${b ? MB.avatar(b.color, b.shape, 24) : ""}</span><span class="rv-h1 ell">${MB.u(a.title)}</span></div>
      <div class="rv-sub"><span>${esc(a.bot || b?.name || "")}</span><span class="mb-chip">${esc(fileLabel())}</span>${wf(ver()?.stage)}${chip(st.v === a.currentVersion ? a.status : (ver()?.decision || "superseded"))}${a.archived ? `<span class="mb-chip">Archived</span>` : ""}</div>`;
  }

  // Listen: documents read their own text; a dashboard or design reads the short plain summary its Bot wrote in --note, never the page code.
  // The speaker mark is drawn only on a phone's board bar, where the word would push Approve off the screen at the largest text size.
  const LISTEN_MARK = '<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>';
  const listenBtn = (what) => `<button type="button" class="mb-btn mb-listen" data-speak-id="art-${st.art.id}" data-listen="${what}" aria-label="Listen">${SV(LISTEN_MARK, 18)}<span class="hd-listen-t">Listen</span></button>`;
  document.addEventListener("click", (e) => {
    const b = e.target.closest("[data-listen]"); if (!b || !b.closest("#rv-bar")) return;
    const id = `art-${st.art.id}`;
    const t = (b.dataset.listen === "doc" ? $id("rv-doc")?.innerText || "" : `${st.art.title}. ${ver()?.note || ""}`).replace(/\s+/g, " ").trim().slice(0, 20000);
    if (!t) return MB.toast("Nothing here to read aloud.", { kind: "error" });
    MB.speech?.toggle?.(id, t);
  });

  // Top bar above the preview: size toggle, version pills, full screen.
  function paintBar() {
    if (isFile() && !boardish()) return paintBarFile();
    const a = st.art, review = st.rmode === "review";
    const waiting = a.status === "pending";
    if (boardish()) {
      const ph = MB.narrow();
      $id("rv-bar").innerHTML = `${isSheet() || isFile() || isWb() ? "" : `<div class="k-seg" role="group" aria-label="Preview size">
          <button data-mode="desktop" class="${st.mode === "desktop" ? "on" : ""}" aria-pressed="${st.mode === "desktop"}">Desktop</button><button data-mode="phone" class="${st.mode === "phone" ? "on" : ""}" aria-pressed="${st.mode === "phone"}">Phone</button></div>`}
        ${isSheet() || (isFile() && pagedHere()) || !(ver()?.note || "").trim() ? "" : listenBtn("board")}${a.versions.length > 1 ? `<select class="k-select" id="bv-ver" aria-label="Version">${[...a.versions].reverse().map((v) => `<option value="${v.version}" ${v.version === st.v ? "selected" : ""}>${ph ? "v" : "Version "}${v.version}${v.stage === "wireframe" ? (ph ? " (sketch)" : " · Wireframe") : ""}</option>`).join("")}</select>` : ""}${isWb() ? BK()?.bar() || "" : ""}`;
      return;
    }
    $id("rv-bar").innerHTML = `${isSheet() ? "" : `<div class="rv-toggle" role="group" aria-label="Preview size">
        <button data-mode="desktop" class="${st.mode === "desktop" ? "on" : ""}" aria-pressed="${st.mode === "desktop"}">Desktop</button>
        <button data-mode="phone" class="${st.mode === "phone" ? "on" : ""}" aria-pressed="${st.mode === "phone"}">Phone</button></div>`}
      ${review && a.versions.length > 1 ? `<div class="rv-pills" role="group" aria-label="Version">${a.versions.map((v) => `<button data-ver="${v.version}" class="${v.version === st.v ? "on" : ""}" aria-pressed="${v.version === st.v}" title="${v.stage === "wireframe" ? "Wireframe" : ""}">v${v.version}</button>`).join("")}</div>` : ""}
      ${a.status === "rejected" && !review ? `<button class="mb-btn" data-reopen ${st.busy ? "disabled" : ""}>Restore</button>` : ""}
      ${review ? `<button class="mb-btn" data-rmode="view">Close review</button>` : `<button class="mb-btn primary ${waiting ? "attn" : ""}" data-rmode="review">${waiting ? "Review" : "Review tools"}</button>`}`;
  }

  // The preview. Rebuilt only when the version or the size mode changes, so a live update doesn't reload it.
  function paintStage() {
    if (isFile()) return paintStageFile();
    const wrap = $id("rv-stage-wrap");
    const key = `${st.art.id}/${st.v}/${st.mode}`;
    const pageKey = `${st.art.id}/${st.v}`;
    const stageNow = document.getElementById("rv-stage");
    if (wrap.dataset.key !== key && wrap.dataset.pageKey === pageKey && stageNow && stageNow.classList.contains("ready")) {
      // Same page, Desktop or Phone chosen: resize the frame that is already loaded. Rebuilding it reloaded the whole board
      // and showed an empty box for a second or two on every switch (Rob's 21 Nov recording).
      wrap.dataset.key = key;
      const tall = !!pageHeight();
      stageNow.classList.remove("desktop", "phone", "tall");
      stageNow.classList.add(st.mode);
      if (tall) stageNow.classList.add("tall");
      const fr = document.getElementById("rv-iframe");
      if (fr) { if (tall) fr.setAttribute("scrolling", "no"); else fr.removeAttribute("scrolling"); }
    } else if (wrap.dataset.key !== key) {
      wrap.dataset.key = key;
      wrap.dataset.pageKey = pageKey;
      // With the page's height from the Bot, the frame is drawn that tall with no scrolling inside, so a
      // pin stays on its spot; the column scrolls instead. Without it, the page scrolls as before.
      const tall = !!pageHeight();
      wrap.innerHTML = `<div class="rv-stage ${st.mode} ${tall ? "tall" : ""}${isWb() ? " wb" : ""}" id="rv-stage"><div class="rv-frame" id="rv-frame">
        <iframe id="rv-iframe" aria-label="Preview of ${esc(st.art.title)}, version ${st.v}" sandbox="${SANDBOX}" referrerpolicy="no-referrer" ${tall ? 'scrolling="no"' : ""} src="${rawUrl(st.art.id, st.v)}${isWb() ? (PAINT || "?paint=safe") + (BK()?.query() || "") : PAINT}"></iframe></div>
        <div class="rv-wait" role="status">Loading the board…</div><div class="rv-pins" id="rv-pins" aria-label="Comments on the board"></div></div>`;
      readySoon(wrap);
    }
    fit();
    paintPins();
  }
  // The page inside the frame is white until it has loaded. On a dark app that showed as a bright empty box that
  // then jumped to the board (the flash in Rob's video). The frame stays hidden on a calm tile until the page loads, then fades in.
  document.addEventListener("load", (e) => { const f = e.target; if (f && f.id === "rv-iframe") { f.closest(".rv-stage")?.classList.add("ready"); st.frameAt = Date.now(); } }, true);
  // A page that loads slowly (a font or script that hangs) must not stay hidden: show the frame after 1.8 s whatever happens.
  // Once the page is showing, the frame is made one pixel narrower for a single frame and then restored. A size change makes the browser redraw
  // the framed page from scratch, which is what opening the Comments pane did by accident and what cleared the doubled copy on Rob's Windows screen.
  const redrawOnce = (stage) => { const f = stage.querySelector("iframe"); if (!f) return; f.style.width = "calc(100% - 1px)"; requestAnimationFrame(() => requestAnimationFrame(() => { f.style.width = ""; })); };
  const readySoon = (root) => { const stage = root?.querySelector?.(".rv-stage"); if (stage) setTimeout(() => { stage.classList.add("ready"); requestAnimationFrame(() => redrawOnce(stage)); }, 1800); }; // the stage built now, not whatever is there in 1.8 s
  const pageHeight = () => { if (isWb() && BK()) return 1; // without whiteboard.js the board is drawn like any page, never 1 px high
    const v = ver(); return st.mode === "phone" ? v?.phoneHeight : v?.height; };

  // Phone mode is a 390 px frame, centered. Desktop fills the column; when the column is narrow it is
  // drawn 1200 px wide and scaled down, so the user sees the real desktop layout.
  function fit() {
    const wrap = $id("rv-stage-wrap"), stage = document.getElementById("rv-stage"), frame = document.getElementById("rv-frame");
    if (stage && !frame && isFile() && stage.classList.contains("deck")) { // a deck: the biggest 16:9 slide the room allows, centred
      const c = getComputedStyle(wrap), cw = wrap.clientWidth - parseFloat(c.paddingLeft) - parseFloat(c.paddingRight), ch = wrap.clientHeight - parseFloat(c.paddingTop) - parseFloat(c.paddingBottom);
      const w = Math.max(240, Math.floor(Math.min(cw, ch * 16 / 9)));
      if (stage.style.width !== `${w}px`) { stage.style.width = `${w}px`; stage.style.height = `${Math.round(w * 9 / 16)}px`; }
      wrap.classList.remove("fits"); return;
    }
    if (!stage || !frame) { wrap?.classList.remove("fits"); return; }
    if (isWb() && BK()?.fit({ wrap, stage, frame })) { wrap.classList.remove("fits"); return; } // the kit says how tall its drawing is
    const cs = getComputedStyle(wrap), padX = parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight), padY = parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom);
    const cw = (wrap.clientWidth - padX) || 360;
    const ch = wrap.clientHeight - padY + (wrap.classList.contains("bv-stage") ? 16 : 0);
    const target = ch > 160 ? ch - 16 : Math.max(480, Math.min(innerHeight - 210, 820)); // the board fills the room it has
    let w, h, s = 1;
    const ph = pageHeight();
    if (ph && st.mode === "phone") { w = PHONE.w; h = ph; s = Math.min(1, cw / (w + 14)); }
    else if (ph) { w = 1280; h = ph; s = Math.min(1, cw / w); }
    else if (st.mode === "phone") { w = PHONE.w; h = PHONE.h; s = Math.min(1, cw / (w + 14), target / h); }
    else if (cw >= 1000) { w = cw; h = target; }
    else { w = 1200; s = cw / w; h = Math.round(target / s); }
    // Write a style only when it changed: a write that changes nothing still makes the browser lay out and repaint the board.
    const put = (el, prop, val) => { if (el.style[prop] !== val) el.style[prop] = val; };
    put(frame, "width", `${w}px`); put(frame, "height", `${h}px`); shrink(frame, s);
    put(stage, "width", `${Math.round(w * s)}px`); put(stage, "height", `${Math.round(h * s)}px`);
    // A board that fits needs no scrolling box around it. On Rob's Windows laptop (150% display scale) Chrome drew every word of a
    // framed page twice, slightly offset, whenever the frame sat in a box that can scroll; the same frame in a box that cannot was
    // clean (tested on his screen, Nov 24). So the box only scrolls when the board is really bigger than the room (tall pages, phone mode on a small window).
    wrap.classList.toggle("fits", wrap.scrollWidth <= wrap.clientWidth + 2 && wrap.scrollHeight <= wrap.clientHeight + 2);
  }
  // Resizes (a window drag, a screenshot tool, the panel opening) arrive in bursts: fit once per frame, never in the middle of one.
  let fitRaf = 0;
  const fitSoon = () => { if (!fitRaf) fitRaf = requestAnimationFrame(() => { fitRaf = 0; if (active() && st.art && boardish() && !isSheet()) fit(); }); };
  addEventListener("resize", () => { if (active() && st.art) fit(); });

  // ---- a file handed in for review (A3, spec 0.20) -------------------------------------
  // The same frame, the same four tools and the same pins as a board. The file is drawn by the app (text, Markdown,
  // pictures) or shown as a card with Open and Download. Pins are on page "p1": a text or a picture is one page.
  const EXT_NAME = { md: "Markdown", txt: "Text", log: "Log", csv: "CSV sheet", tsv: "TSV sheet", json: "JSON", html: "Web page", svg: "Picture", png: "Picture", jpg: "Picture", webp: "Picture", gif: "Picture",
    pdf: "PDF", docx: "Word document", doc: "Word document", odt: "Document", xlsx: "Excel sheet", xls: "Excel sheet", ods: "Sheet", pptx: "Slides", ppt: "Slides", odp: "Slides", epub: "Book", zip: "Archive" };
  const kindName = (format) => EXT_NAME[format] || (format && format !== "bin" ? `${String(format).toUpperCase()} file` : "File");
  // PDF, Office files and books: drawn as pages when the server has the tools (it says so in /api/files/preview-support).
  // Formats the server can convert (plan() in server/src/features/export.rs): only these get "Download as…" on a card.
  const CONVERTS = ["docx", "odt", "xlsx", "ods", "pptx", "odp", "mp4", "mov", "webm", "mkv", "avi", "m4v", "wav", "m4a", "ogg", "flac", "aac"];
  const PAGED = ["pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp", "doc", "xls", "ppt", "epub"];
  const NO_PREVIEW = "Can't preview this file. Open it or download it.";
  // What the server could make of this version: { state: "loading" | "ready" | "unavailable", kind, count, capped, diff }, or null for other files.
  function previewOf(v) {
    if (!v || !PAGED.includes(v.format)) return null;
    if (!support?.formats?.includes(v.format)) return { state: "unavailable" }; // no tool here: the card, at once
    const key = `${st.art.id}/${v.version}`;
    if (st.pv?.key === key) return st.pv;
    st.pv = { key, state: "loading" };
    const done = (r) => {
      if (st.pv?.key !== key) return;
      st.pv = { key, ...r };
      if (active() && st.art && `${st.art.id}/${st.v}` === key) { const w = $id("rv-stage-wrap"); if (w) w.dataset.key = ""; paintBar(); paintStage(); paintTools(); paintSend(); }
    };
    MB.api("GET", `/api/artifacts/${st.art.id}/v/${v.version}/pages`).then((r) => done(r.state === "ready" ? r : { state: "unavailable" })).catch(() => done({ state: "unavailable" }));
    return st.pv;
  }
  // How the page draws a version: "image", "md", "text", "html", "pages" (page pictures), "loading", or "card" (what can't be shown).
  function fileKind(v) {
    const f = v?.format || "";
    const pv = previewOf(v);
    if (pv) return pv.state === "loading" ? "loading" : pv.state === "ready" ? (pv.kind === "html" ? "html" : "pages") : "card";
    if (["png", "jpg", "webp", "gif", "svg"].includes(f)) return "image";
    if (f === "md") return "md";
    if (f === "csv" || f === "tsv") return "sheet";
    if (["txt", "log", "json"].includes(f)) return "text";
    if (f === "html") return "html";
    return "card";
  }
  const downloadName = () => {
    const base = String(st.art.title).replace(/[^A-Za-z0-9_-]+/g, " ").trim().split(/\s+/).join("-").slice(0, 60) || "file";
    return `${base}.${ver()?.format || "bin"}`;
  };
  const money = (n) => `$${n >= 100 ? Math.round(n) : n.toFixed(2)}`;
  const projectOf = (a) => {
    const name = st.job?.project || (a.projectId ? (MB.rooms?.list?.() || []).find((r) => r.id === a.projectId)?.name : "") || "";
    return a.projectId && name ? { id: a.projectId, name } : null;
  };

  function paintHeadFile() {
    const a = st.art, b = MB.bot(a.botId), v = ver(), pj = projectOf(a);
    const jobId = /^\d+$/.test(String(a.jobId || "")) ? a.jobId : null;
    const cost = st.job && st.job.costUsd != null ? st.job.costUsd : null;
    const chipStatus = st.v === a.currentVersion ? a.status : (v?.decision || "superseded");
    $id("rv-head").innerHTML = `<div class="rv-hrow"><span class="rv-avatar">${b ? MB.avatar(b.color, b.shape, 36) : ""}</span>
      <div class="rv-hmain"><div class="rv-h1">${MB.u(a.title)}</div>
        <div class="rv-sub"><span>${esc(a.bot || b?.name || "")}</span><span class="mb-chip">${esc(a.type === "presentation" && v?.format === "md" ? MB.t("Slides") : kindName(v?.format))}</span>
          <span class="rv-vnow" title="Version ${st.v} of ${a.currentVersion}">v${st.v} of ${a.currentVersion}</span>${chip(chipStatus)}
          <span>${esc(MB.when(v?.createdAt || a.updatedAt))}</span>
          ${jobId ? `<a class="rv-link" href="#job/${jobId}" data-fk="rvjob">${st.job?.title ? MB.t("Job: {0}", MB.u(st.job.title)) : "Open the job"}</a>` : ""}
          ${pj ? `<a class="rv-link" href="#view=room&id=${encodeURIComponent(pj.id)}">${MB.t("Sprint: {0}", MB.u(pj.name))}</a>` : ""}
          ${cost != null && cost > 0 ? `<span class="mono rv-cost" title="What this job's runs would cost at API prices">${esc(money(cost))} so far</span>` : ""}</div></div></div>`;
  }

  // "Checked": only what the server measured. The Bot's own note sits beside it, marked as the Bot's words.
  function paintChecked() {
    const el = $id("rv-checked"); if (!el) return;
    const v = ver(), facts = Array.isArray(v?.checked) ? v.checked : [];
    const cap = (t) => { t = String(t); return t.charAt(0).toUpperCase() + t.slice(1); };
    const list = facts.map((f) => `<span class="rv-fact ${f.ok ? "" : "bad"}">${f.ok ? "" : `<span class="rv-warn" aria-hidden="true">!</span>`}${esc(cap(f.text))}${f.ok ? "" : `<span class="sr-only"> (needs a look)</span>`}</span>`).join(`<span class="rv-sep" aria-hidden="true">·</span>`);
    const note = String(v?.note || "").trim();
    const bad = facts.some((f) => !f.ok), first = facts[0] ? esc(cap(facts[0].text)) : "";
    // Only "Checked: opens fine" shows; the numbers are one tap away. A problem is never tucked away.
    const checked = !facts.length ? `<div class="rv-chrow"><span class="rv-clabel">Checked</span><span class="mb-sub">Nothing was measured for this version.</span></div>`
      : bad || facts.length === 1 ? `<div class="rv-chrow"><span class="rv-clabel">Checked</span>${list}</div>`
      : `<details class="rv-chrow rv-chdet"><summary><span class="rv-clabel">Checked</span><span class="rv-fact">${first}</span><span class="rv-more mb-sub">Details</span></summary><div class="rv-chrow rv-chmore">${list}</div></details>`;
    el.innerHTML = `${checked}
      ${note ? `<div class="rv-chrow rv-bnote"><span class="rv-ntag">${esc(st.art.bot || "The Bot")}'s note</span><q translate="no" title="${esc(note)}">${esc(note.length > 200 ? note.slice(0, 199) + "…" : note)}</q></div>` : ""}`;
  }

  function paintQueue() {
    const el = $id("rv-queue"); if (!el) return;
    const q = st.queue, i = q ? q.indexOf(st.id) : -1;
    el.innerHTML = i < 0 ? "" : `<span class="rv-qpos mono" aria-live="polite">${i + 1} of ${q.length}</span>
      <button class="mb-btn rv-qb" data-qprev aria-label="Previous file" ${i > 0 ? "" : "disabled"}>&lsaquo;</button><button class="mb-btn rv-qb" data-qnext aria-label="Next file" ${i < q.length - 1 ? "" : "disabled"}>&rsaquo;</button>`;
  }
  function go(dir) {
    const q = st.queue; if (!q) return;
    const i = q.indexOf(st.id) + dir;
    if (i >= 0 && i < q.length) showFile(q[i], dir);
  }

  // The keys hint: shown once on a laptop, then remembered. It stays while this review lasts.
  const HINT_KEY = "mb.review.keys";
  function paintHint() {
    const el = $id("rv-hint"); if (!el) return;
    if (!hintLive && !MB.narrow() && st.queue) {
      let seen = false;
      try { seen = localStorage.getItem(HINT_KEY) === "1"; } catch { /* storage may be blocked */ }
      if (!seen) { hintLive = true; try { localStorage.setItem(HINT_KEY, "1"); } catch { /* fine */ } }
    }
    el.innerHTML = hintLive && !MB.narrow() ? `<p class="s-hint rv-keys"><kbd>A</kbd> approve · <kbd>C</kbd> comment · <kbd>H</kbd> ask for changes · <kbd>X</kbd> reject · <kbd>&larr;</kbd> <kbd>&rarr;</kbd> files · <kbd>Esc</kbd> Library</p>` : "";
  }

  // Ask for changes and Reject open their one box first (the same words as on a board).
  function paintAsk() {
    const el = $id("rv-ask"); if (!el) return;
    if (!st.ask) { el.innerHTML = ""; el.dataset.mode = ""; return; }
    const n = st.drafts.filter((d) => d.text).length;
    const key = `${st.ask}|${st.error}|${n}`;
    if (el.dataset.mode === key) return; // keep what is being typed
    el.dataset.mode = key;
    const changes = st.ask === "changes", bot = esc(st.art.bot || "the Bot");
    el.innerHTML = `<div class="rv-askbox" role="group" aria-label="${changes ? "Ask for changes" : "Reject"}">
      <label class="rv-h" for="rv-asktext">${changes ? "What should change?" : "Why? (optional)"}</label>
      <textarea id="rv-asktext" data-mic rows="3" maxlength="2000" placeholder="${changes ? `Tell ${bot} what to change.` : "A line is enough. Nothing starts: the Bot reads it at its next task."}">${esc(st.text)}</textarea>
      ${n ? `<div class="mb-sub">${n} pinned comment${n === 1 ? "" : "s"} go${n === 1 ? "es" : ""} with it.</div>` : ""}
      ${st.error ? `<div class="rv-error" role="alert">${esc(st.error)}</div>` : ""}
      <div class="rv-btns"><button class="mb-btn" data-ask-no>Cancel</button><button class="mb-btn ${changes ? "primary" : "danger"}" data-ask-go ${st.busy ? "disabled" : ""}>${changes ? "Ask for changes" : "Reject"}</button></div></div>`;
  }
  function openAsk(kind) {
    if (st.busy) return;
    st.ask = kind; st.error = ""; st.cmode = false; st.drafts = st.drafts.filter((d) => d.text);
    paintTools(); paintPins(); paintAsk();
    $id("rv-asktext")?.focus();
    $id("rv-ask")?.scrollIntoView?.({ block: "nearest" });
  }
  function closeAsk() { st.ask = null; st.error = ""; paintTools(); paintAsk(); }

  function paintBarFile() {
    const a = st.art, v = ver(), kind = fileKind(v);
    const pills = a.versions.length > 1 ? `<div class="rv-pills" role="group" aria-label="Version">${a.versions.map((x) => `<button data-ver="${x.version}" class="${x.version === st.v ? "on" : ""}" aria-pressed="${x.version === st.v}">v${x.version}</button>`).join("")}</div>` : "";
    // A card has its own Open and Download, so the bar doesn't repeat them there.
    const own = kind === "card" || kind === "loading";
    const can = kind === "pages" && st.pv?.diff && st.v > 1;
    const say = (kind === "md" || kind === "text") ? listenBtn("doc") : "";
    $id("rv-bar").innerHTML = `${pills}<span class="grow"></span>${say}${can ? `<button class="mb-btn" data-changes aria-pressed="${st.changesOn}">What changed</button>` : ""}${own ? "" : `<a class="mb-btn" href="${rawUrl(a.id, st.v)}" target="_blank" rel="noopener" data-fk="rvopen">Open</a>
      ${MB.exportMenu ? `<button type="button" class="mb-btn" data-export data-fk="rvdownload">${esc(MB.exportLabel())}</button>` : `<a class="mb-btn" href="${rawUrl(a.id, st.v)}?raw=1" download="${esc(downloadName())}" data-fk="rvdownload">Download</a>`}`}`;
    paintChanges(can);
  }

  // "What changed": the lines of text added and removed since the version before (from the server's text of the two files).
  async function toggleChanges() {
    st.changesOn = !st.changesOn;
    if (st.changesOn) await loadChanges();
    paintBar();
  }
  // On the Boards screen "What changed" is a window opened from the ⋯ menu.
  async function showChanges() {
    st.changesOn = true;
    const key = `${st.art.id}/${st.v}`;
    MB.dialog({ title: `Compared with v${st.v - 1}`, body: `<div id="rv-chg">${changesHtml()}</div>`, actions: [{ label: "Close" }], onClose: () => { st.changesOn = false; } });
    await loadChanges();
    const box = document.getElementById("rv-chg");
    if (box && st.changes?.key === key) box.innerHTML = changesHtml();
  }
  async function loadChanges() {
    const key = `${st.art.id}/${st.v}`;
    if (st.changes?.key === key) return;
    st.changes = { key, loading: true };
    paintChanges(true); if (boardish()) { const bx = document.getElementById("rv-chg"); if (bx) bx.innerHTML = changesHtml(); }
    let r;
    try { r = await MB.api("GET", `/api/artifacts/${st.art.id}/v/${st.v}/changes`); } catch { r = { available: false }; }
    if (st.changes?.key === key) { st.changes = { key, ...r }; paintChanges(true); }
  }
  // The lines added and removed since the version before, as HTML (the old file page and the Boards screen both use it).
  function changesHtml() {
    const c = st.changes?.key === `${st.art.id}/${st.v}` ? st.changes : null;
    let body;
    if (!c || c.loading) body = `<p class="mb-sub">Comparing with v${st.v - 1}…</p>`;
    else if (!c.available) body = `<p class="mb-sub">Can't compare these two versions.</p>`;
    else if (!c.lines.length) body = `<p class="mb-sub">The text is the same as in v${c.against}. Only the looks may differ.</p>`;
    else body = `<p class="mb-sub">Since v${c.against}: ${c.added} line${c.added === 1 ? "" : "s"} added, ${c.removed} removed.${c.rough ? " This is a rough comparison." : ""}</p>
      <ul class="rv-difflist">${c.lines.map((l) => `<li class="${l.op === "+" ? "add" : "del"}"><span class="rv-dop" aria-hidden="true">${l.op === "+" ? "+" : "−"}</span><span class="sr-only">${l.op === "+" ? "Added: " : "Removed: "}</span>${MB.u(l.text)}</li>`).join("")}</ul>
      ${c.truncated ? `<p class="mb-sub">Only the first ${c.lines.length} changes are shown.</p>` : ""}`;
    return body;
  }
  function paintChanges(can) {
    const el = $id("rv-changes"); if (!el) return;
    if (!can || !st.changesOn) { el.innerHTML = ""; return; }
    const body = changesHtml();
    el.innerHTML = `<div class="rv-box rv-changesbox"><div class="rv-h">What changed</div>${body}</div>`;
  }

  // The file itself. Rebuilt only when the file or the version changes.
  function paintStageFile() {
    const wrap = $id("rv-stage-wrap"), a = st.art, v = ver(), kind = a.type === "presentation" && v?.format === "md" && MB.slides ? "deck" : fileKind(v); // a Markdown deck is drawn by slides.js
    const key = `f${a.id}/${st.v}/${kind}`;
    if (wrap.dataset.key !== key) {
      wrap.dataset.key = key;
      const raw = `${rawUrl(a.id, st.v)}?raw=1`, pins = `<div class="rv-pins" id="rv-pins" aria-label="Comments on the file"></div>`;
      if (kind === "image") wrap.innerHTML = `<div class="rv-stage file image" id="rv-stage"><img class="rv-img" src="${raw}" alt="${esc(a.title)}, version ${st.v}">${pins}</div>`;
      else if (kind === "html") { wrap.innerHTML = `<div class="rv-stage file site${a.type === "presentation" ? " deck" : ""}" id="rv-stage"><iframe id="rv-iframe" aria-label="${esc(a.title)}, version ${st.v}" sandbox="${SANDBOX}" referrerpolicy="no-referrer" src="${PAGED.includes(v?.format) ? `${rawUrl(a.id, st.v)}/pages/page.html` : `${rawUrl(a.id, st.v)}${PAINT}`}"></iframe>${pins}</div>`; readySoon(wrap); if (a.type === "presentation") fitSoon(); }
      else if (kind === "loading") wrap.innerHTML = `<div class="rv-stage file card" id="rv-stage"><div class="rv-filecard" role="status"><span class="rv-spin" aria-hidden="true"></span><div class="rv-fname">${esc(a.title)}</div><div class="mb-sub">Preparing the pages…</div></div>${pins}</div>`;
      else if (kind === "pages") {
        const n = st.pv.count || 1;
        const unit = ["pptx", "odp"].includes(v?.format) ? "Slide" : "Page";
        wrap.innerHTML = `<div class="rv-stage file pages${unit === "Slide" ? " slides" : ""}" id="rv-stage">${Array.from({ length: n }, (_, i) => `<figure class="rv-pgf"><div class="rv-pg"><img src="${rawUrl(a.id, st.v)}/pages/${i + 1}.png" alt="${MB.t(unit)} ${i + 1} of ${n}" decoding="async"><div class="rv-pins" data-page="${i + 1}" aria-label="Comments on page ${i + 1}"></div></div>
          <figcaption class="mb-sub rv-pgno">${MB.t(unit)} ${i + 1} of ${n}</figcaption></figure>`).join("")}${st.pv.capped ? `<p class="mb-sub rv-cut">Only the first ${n} pages are shown. Open the file to read the rest.</p>` : ""}</div>`;
      }
      else if (kind === "card") wrap.innerHTML = `<div class="rv-stage file card" id="rv-stage"><div class="rv-filecard"><span class="rv-fico" aria-hidden="true"><b>${esc(String(v?.format || "file").slice(0, 5).toUpperCase())}</b></span>
          <div class="rv-fname">${MB.u(a.title)}</div><div class="mb-sub">${esc(kindName(v?.format))} · ${esc(sizeText(v?.size || 0))}</div>
          <p class="rv-fnote">${PAGED.includes(v?.format) ? NO_PREVIEW : `${esc(a.bot || "The Bot")} handed this in. It can't be shown here, so open it or download it, then come back to say what you think.`}</p>
          <div class="rv-btns rv-fbtns"><a class="mb-btn primary" href="${rawUrl(a.id, st.v)}" target="_blank" rel="noopener" data-fk="rvopen-card">Open</a><a class="mb-btn" href="${raw}" download="${esc(downloadName())}" data-fk="rvdownload-card">Download</a>${MB.exportMenu && CONVERTS.includes(v?.format) ? `<button type="button" class="mb-btn" data-export data-fk="rvdownloadas-card">Download as…</button>` : ""}</div></div>${pins}</div>`;
      else if (kind === "sheet") { // a table edge to edge; its pins live inside the scrolling layer (see sheetPage)
        wrap.innerHTML = `<div class="rv-stage file sheetstage" id="rv-stage"><div class="rv-doc sheet" id="rv-doc"><p class="mb-sub">Loading…</p></div></div>`;
        loadDoc(key, raw, kind, v?.format);
      }
      else if (kind === "deck") wrap.innerHTML = `<div class="rv-stage file doc deck-md" id="rv-stage"><article class="rv-doc deck" id="rv-doc"><p class="mb-sub">Loading…</p></article></div>`, loadDoc(key, raw, kind, v?.format);
      else { // md and plain text: a clean page the app draws itself, so a pin stays on its spot
        wrap.innerHTML = `<div class="rv-stage file doc" id="rv-stage"><article class="rv-doc ${kind}" id="rv-doc"><p class="mb-sub">Loading…</p></article>${pins}</div>`;
        loadDoc(key, raw, kind, v?.format);
      }
    }
    paintPins();
  }
  const sizeText = (n) => (n < 1024 ? `${n} bytes` : n < 1048576 ? `${(n / 1024).toFixed(1)} KB` : `${(n / 1048576).toFixed(1)} MB`);

  const MAX_SHOWN = 200000;
  async function loadDoc(key, url, kind, format) {
    let html;
    try {
      const r = await fetch(url);
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      let text = await r.text();
      const cut = text.length > MAX_SHOWN;
      if (cut) text = text.slice(0, MAX_SHOWN);
      html = (kind === "deck" ? "" : kind === "md" ? mdPage(text) : kind === "sheet" ? sheetPage(text, format === "tsv" ? "\t" : ",", url) : `<pre class="rv-pre">${esc(text)}</pre>`) + (cut ? `<p class="mb-sub rv-cut">Only the first part is shown. Open the file to read the rest.</p>` : "");
      if (!text.trim()) html = `<p class="mb-sub">This file has no text in it.</p>`;
    } catch { html = `<p class="mb-sub">Couldn't load the text. Use Open or Download.</p>`; }
    const doc = $id("rv-doc");
    if (doc && $id("rv-stage-wrap")?.dataset.key === key) { doc.innerHTML = html; paintPins(); MB._emit({ type: "fileStage", key }); }
  }

  // ---- Sheet: a .csv or .tsv drawn as a read-only table. Click a column name to sort; on a phone the table scrolls
  // sideways with the first column pinned. Plain JavaScript in the page; no formulas, no editing.
  function parseCsv(src, sep) {
    const rows = []; let row = [], cell = "", q = false;
    const t = String(src).replace(/^\uFEFF/, "");
    for (let i = 0; i < t.length; i++) {
      const c = t[i];
      if (q) { if (c === '"') { if (t[i + 1] === '"') { cell += '"'; i++; } else q = false; } else cell += c; }
      else if (c === '"' && !cell) q = true;
      else if (c === sep) { row.push(cell); cell = ""; }
      else if (c === "\n" || c === "\r") { if (c === "\r" && t[i + 1] === "\n") i++; row.push(cell); cell = ""; rows.push(row); row = []; }
      else cell += c;
    }
    if (cell || row.length) { row.push(cell); rows.push(row); }
    return rows.filter((r) => r.some((x) => x.trim() !== ""));
  }
  const NUM = /^\s*[-+]?\$?\s*\d[\d,]*(\.\d+)?\s*%?\s*$/;
  const numOf = (x) => parseFloat(String(x).replace(/[$,%\s]/g, ""));
  const sheetOf = {}; // sheetOf.cur = { head, rows, numeric, col, dir, orig, url }
  function applySort(s) {
    if (s.col < 0) { s.rows = s.orig.slice(); return; }
    const c = s.col;
    const cmp = s.numeric[c] ? (a, b) => numOf(a[c]) - numOf(b[c]) : (a, b) => String(a[c] ?? "").localeCompare(String(b[c] ?? ""), undefined, { numeric: true, sensitivity: "base" });
    const blank = (r) => String(r[c] ?? "").trim() === "";
    s.rows = s.orig.slice().sort((a, b) => (blank(a) - blank(b)) || s.dir * cmp(a, b)); // empty cells stay last
  }
  function sheetPage(src, sep, url) {
    const all = parseCsv(src, sep);
    if (!all.length) return "";
    const head = all[0], rows = all.slice(1), n = head.length;
    rows.forEach((r, i) => { r.i = i; }); // each row knows its place in the file, so a pin can follow it when the table is sorted
    const numeric = head.map((_, c) => { const vals = rows.map((r) => r[c] || "").filter((x) => x.trim() !== ""); return vals.length > 0 && vals.every((x) => NUM.test(x)); });
    const prev = sheetOf.cur, cur = { head, rows, numeric, col: -1, dir: 1, orig: rows.slice(), url };
    if (prev && prev.url === url && prev.col < n) { cur.col = prev.col; cur.dir = prev.dir; applySort(cur); } // Review and View keep the sort
    sheetOf.cur = cur;
    // The scrolling layer holds the table and the pins together, so a pin moves with the table.
    return `<div class="rv-sheetwrap" id="rv-sheetwrap" tabindex="0" role="region" aria-label="Table, ${rows.length} rows and ${n} columns. Scrolls sideways."><div class="rv-sheetin" id="rv-sheetin"><div id="rv-sheet">${sheetTable()}</div><div class="rv-pins rv-spins" id="rv-spins" aria-label="Comments on the sheet"></div></div></div>
      <p class="mb-sub rv-sheetcount">${rows.length} row${rows.length === 1 ? "" : "s"}, ${n} column${n === 1 ? "" : "s"}</p>`;
  }
  function sheetTable() {
    const s = sheetOf.cur, n = s.head.length;
    const th = s.head.map((h, c) => {
      const on = s.col === c, dir = on ? (s.dir > 0 ? "ascending" : "descending") : "none";
      return `<th scope="col" aria-sort="${dir}" class="${s.numeric[c] ? "rv-n" : ""}"><button type="button" class="rv-sort" data-sort="${c}" aria-label="Sort by ${esc(h || `column ${c + 1}`)}">${esc(h)}<span class="rv-arr" aria-hidden="true">${on ? (s.dir > 0 ? "▲" : "▼") : ""}</span></button></th>`;
    }).join("");
    const body = s.rows.map((r) => `<tr data-r="${r.i}">${Array.from({ length: n }, (_, c) => (c === 0 ? `<th scope="row">${esc(r[c] ?? "")}</th>` : `<td class="${s.numeric[c] ? "rv-n" : ""}">${esc(r[c] ?? "")}</td>`)).join("")}</tr>`).join("");
    return `<table class="rv-sheettable"><thead><tr>${th}</tr></thead><tbody>${body}</tbody></table>`;
  }
  // Download CSV: the file's own rows in the file's own order (not the sorted view), UTF-8 with a BOM so Excel and Google Sheets read accents right.
  function downloadCsv() {
    const s = sheetOf.cur; if (!s) { MB.toast("The table is still loading."); return; }
    const q = (x) => { x = String(x ?? ""); return /[",\r\n]/.test(x) ? `"${x.replace(/"/g, '""')}"` : x; };
    const text = [s.head, ...s.orig].map((r) => Array.from({ length: s.head.length }, (_, c) => q(r[c])).join(",")).join("\r\n") + "\r\n";
    const url = URL.createObjectURL(new Blob(["\uFEFF", text], { type: "text/csv;charset=utf-8" }));
    const a = document.createElement("a"); a.href = url; a.download = downloadName().replace(/\.[^.]+$/, "") + ".csv";
    document.body.appendChild(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(url), 2000);
  }
  // The pinned column and the header are never allowed to hide what scrolls into view next to them.
  function sheetPad() {
    const w = $id("rv-sheetwrap"); if (!w) return;
    const h = w.querySelector("thead th:first-child"), hd = w.querySelector("thead");
    w.style.scrollPaddingLeft = `${h ? h.offsetWidth : 0}px`; w.style.scrollPaddingTop = `${hd ? hd.offsetHeight : 0}px`;
  }
  function sortSheet(c) {
    const s = sheetOf.cur; if (!s) return;
    if (s.col === c) { if (s.dir > 0) s.dir = -1; else { s.col = -1; s.dir = 1; } } else { s.col = c; s.dir = 1; }
    applySort(s);
    const el = $id("rv-sheet"); if (!el) return;
    el.innerHTML = sheetTable(); sheetPad();
    const btn = el.querySelector(`[data-sort="${c}"]`);
    btn?.focus({ preventScroll: true });
    btn?.closest("th")?.scrollIntoView({ block: "nearest", inline: "nearest" }); // fully in view, clear of the pinned column
    placeSheetPins();
  }
  document.addEventListener("click", (e) => { const b = e.target.closest?.("#rv-sheet [data-sort]"); if (b) sortSheet(+b.dataset.sort); });

  // Pins on a sheet are anchored to a row and a column (not to a spot on the screen): x and y hold the cell and where in it
  // the pin sits, counted in the file's own order (row 0 is the header). They are drawn from the cell's place right now, so
  // they follow a sort, a sideways scroll and a change of text size, and hide where the pinned column or header covers them.
  const sheetDims = () => { const s = sheetOf.cur; return s ? { T: s.orig.length + 1, N: s.head.length } : null; };
  const anchorOf = (x, y) => {
    const { T, N } = sheetDims(), idx = Math.min(T - 1, Math.max(0, Math.floor(y * T))), c = Math.min(N - 1, Math.max(0, Math.floor(x * N)));
    return { idx, c, fx: x * N - c, fy: y * T - idx };
  };
  let sheetPinPos = new Map(), sheetRaf = 0;
  function addSheetDraft(e) {
    if (st.drafts.some((d) => d.editing) || !sheetDims()) return;
    const cell = document.elementsFromPoint(e.clientX, e.clientY).find((n) => n.matches?.("#rv-sheet th, #rv-sheet td"));
    if (!cell) return;
    const r = cell.getBoundingClientRect(), tr = cell.parentElement, idx = tr.dataset.r != null ? +tr.dataset.r + 1 : 0;
    const fx = Math.min(0.85, Math.max(0.15, (e.clientX - r.left) / r.width)), fy = Math.min(0.85, Math.max(0.15, (e.clientY - r.top) / r.height)), { T, N } = sheetDims();
    st.drafts.push({ x: (cell.cellIndex + fx) / N, y: (idx + fy) / T, view: "p1", text: "", editing: true }); paintPins(); paintSend();
  }
  function paintSheetPins() {
    const layer = $id("rv-spins"); if (!layer || !sheetDims()) return;
    const all = pinsFor().filter((c) => c.x != null && c.y != null && !c.closed);
    sheetPinPos = new Map(all.map((c) => [c.key, { x: c.x, y: c.y }]));
    paintLayer(layer, all);
    const w = $id("rv-sheetwrap");
    if (w && !w.dataset.pinsWired) { w.dataset.pinsWired = "1"; w.addEventListener("scroll", schedulePlace, { passive: true }); }
    sheetPad(); placeSheetPins();
    document.getElementById("rv-pintext")?.focus({ preventScroll: true });
  }
  function schedulePlace() { if (!sheetRaf) sheetRaf = requestAnimationFrame(() => { sheetRaf = 0; placeSheetPins(); }); }
  function placeSheetPins() {
    const layer = $id("rv-spins"), inner = $id("rv-sheetin"), wrap = $id("rv-sheetwrap");
    if (!layer || !inner || !wrap) return;
    const ir = inner.getBoundingClientRect(), wr = wrap.getBoundingClientRect();
    const pinR = wrap.querySelector("thead th:first-child")?.getBoundingClientRect().right ?? wr.left;
    const headB = wrap.querySelector("thead")?.getBoundingClientRect().bottom ?? wr.top;
    const sheetCell = (a) => { const tr = a.idx === 0 ? wrap.querySelector("thead tr") : wrap.querySelector(`tbody tr[data-r="${a.idx - 1}"]`); return tr?.cells[Math.min(a.c, tr.cells.length - 1)]; };
    // A pinned cell gets a faint tint and room on its left, so the pin sits clear of the text and never covers a value.
    wrap.querySelectorAll(".rv-haspin").forEach((c) => c.classList.remove("rv-haspin"));
    const pins = [...layer.querySelectorAll(".rv-pin")].map((p) => { const pos = sheetPinPos.get(p.dataset.pin), a = pos && anchorOf(pos.x, pos.y), cell = a && sheetCell(a); cell?.classList.add("rv-haspin"); return { p, a, cell }; });
    for (const { p, a, cell } of pins) {
      const bub = layer.querySelector(`.rv-pbub[data-for="${p.dataset.pin}"]`);
      if (!cell) { p.style.display = "none"; if (bub) bub.style.display = "none"; continue; }
      const r = cell.getBoundingClientRect(), cx = r.left + 20, cy = r.top + r.height / 2;
      const hidden = (a.c > 0 && cx < pinR) || (a.idx > 0 && cy < headB) || cx > wr.right || cy > wr.bottom;
      const x = cx - ir.left, y = cy - ir.top;
      p.style.display = ""; p.style.left = `${x}px`; p.style.top = `${y}px`; p.style.visibility = hidden ? "hidden" : "";
      if (bub) {
        const bw = bub.offsetWidth, left = Math.max(wr.left + 8, Math.min(cx, wr.right - 8 - bw)); // the note stays inside what you can see
        bub.style.display = ""; bub.style.top = `${y + 18}px`; bub.style.setProperty("--bx", `${left - ir.left}px`); bub.style.visibility = hidden ? "hidden" : "";
      }
    }
  }
  addEventListener("resize", () => { if (active() && st.art && isSheet()) { sheetPad(); schedulePlace(); } });

  // A clean page from Markdown. Everything is escaped first (MB.md does that); headings, rules, quotes and tables are
  // drawn here, the rest (paragraphs, lists, code, links, bold) by the app's own MB.md.
  function mdPage(src) {
    const lines = String(src).replace(/\r\n?/g, "\n").split("\n");
    const out = []; let buf = [], fence = false;
    const flush = () => { if (buf.length && buf.join("").trim()) out.push(MB.md(buf.join("\n").replace(/^\n+|\n+$/g, ""))); buf = []; };
    const inline = (t) => MB.md(t).replace(/^<p>|<\/p>$/g, "");
    for (let i = 0; i < lines.length; i++) {
      const l = lines[i];
      if (/^\s*```/.test(l)) { fence = !fence; buf.push(l); if (!fence) flush(); continue; }
      if (fence) { buf.push(l); continue; }
      let m;
      if ((m = l.match(/^(#{1,6})\s+(.*?)\s*#*\s*$/))) { flush(); const n = Math.min(m[1].length, 4); out.push(`<h${n}>${inline(m[2])}</h${n}>`); continue; }
      if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(l)) { flush(); out.push("<hr>"); continue; }
      if (/^\s{0,3}>/.test(l)) { flush(); const q = []; while (i < lines.length && /^\s{0,3}>/.test(lines[i])) q.push(lines[i++].replace(/^\s{0,3}>\s?/, "")); i--; out.push(`<blockquote>${MB.md(q.join("\n"))}</blockquote>`); continue; }
      if (/^\s*\|.*\|\s*$/.test(l) && /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(lines[i + 1] || "")) {
        flush();
        const cells = (r) => r.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
        const head = cells(l); i += 2; const rows = [];
        while (i < lines.length && /^\s*\|.*\|\s*$/.test(lines[i])) rows.push(cells(lines[i++]));
        i--;
        out.push(`<div class="rv-tablewrap"><table><thead><tr>${head.map((c) => `<th>${inline(c)}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`);
        continue;
      }
      buf.push(l);
    }
    flush();
    return out.join("");
  }

  function paintChanged() {
    const v = ver();
    if (!$id("rv-changed")) return; // a file shows the Bot's note beside "Checked"
    $id("rv-changed").innerHTML = v?.note ? `<p class="rv-note-text">${MB.u(noteOf(v.note))}</p>` : `<p class="mb-sub">The Bot left no note for v${st.v}.</p>`;
  }

  function paintActions() {
    if (boardish()) { paintStatus(); paintDecide(); paintComposer(); return; }
    const a = st.art, v = ver(), box = $id("rv-actions");
    if (!v) return;
    const isCurrent = st.v === a.currentVersion;
    let html = "";
    if (v.decision) {
      const label = { approved: "You approved this version", changes: "You asked for changes", rejected: "You rejected this version" }[v.decision] || "Decided";
      html = `<div class="rv-decided-title">${esc(label)} <span class="mb-sub">· ${esc(MB.when(v.decidedAt))}</span></div>${v.comment ? `<div class="rv-comment">${esc(v.comment)}</div>` : ""}
        ${isCurrent && v.decision === "changes" ? `<div class="mb-sub rv-wait">Waiting for ${esc(a.bot)} to publish a new version.</div>` : ""}`;
    } else if (!isCurrent) {
      html = `<div class="rv-decided-title">An older version</div><div class="mb-sub">Only the latest version (v${a.currentVersion}) can be decided.</div><div class="rv-btns"><button class="mb-btn" data-latest>Show the latest</button></div>`;
    }
    if (a.status === "rejected" && isCurrent) {
      html += `<div class="rv-btns"><button class="mb-btn" data-reopen ${st.busy ? "disabled" : ""}>Restore</button></div><div class="mb-sub">It comes back as ready to review. Its refresh stays paused.</div>`;
    } else if (isCurrent && !isFile() && (!v.decision || v.decision === "approved")) {
      html += `<label class="mb-field rv-field"><span class="rv-h">Note for ${esc(a.bot || "the Bot")}</span>
          <textarea id="rv-text" data-mic rows="3" maxlength="2000" placeholder="Needed for Ask for changes (unless you pinned comments). Optional for Reject.">${esc(st.text)}</textarea></label>
        ${st.error ? `<div class="rv-error" role="alert">${esc(st.error)}</div>` : ""}`;
    }
    const keep = document.activeElement?.id === "rv-text";
    html += st.confirmDel
      ? `<div class="rv-del rv-confirm" role="alertdialog" aria-label="${esc(MB.t("Delete {0}?", a.title))}"><div class="rv-del-q">${MB.t("Delete {0}?", MB.u(a.title))}</div><div class="mb-sub">It goes to the Trash for 30 days. ${esc(a.bot || "The Bot")} is not told.</div>
          <div class="rv-btns"><button class="mb-btn rv-danger" data-del-yes ${st.busy ? "disabled" : ""}>Delete</button><button class="mb-btn" data-del-no>Cancel</button></div></div>`
      : `<div class="rv-del"><button class="mb-btn rv-quiet" data-del>Delete</button></div>`;
    const slot = $id("rv-del-slot");
    if (slot && isFile()) { // a file: Delete sits quietly at the bottom of the panel
      const i = html.lastIndexOf('<div class="rv-del');
      slot.innerHTML = html.slice(i); html = html.slice(0, i);
    }
    box.innerHTML = html;
    if (keep) $id("rv-text")?.focus();
  }

  function paintHistory() {
    if (!$id("rv-history")) return;
    const a = st.art;
    if ($id("rv-hist-l")) $id("rv-hist-l").textContent = `Show history (${a.versions.length})`;
    $id("rv-history").innerHTML = [...a.versions].reverse().map((v) => {
      const d = v.decision ? `<span class="mb-chip ${v.decision === "approved" ? "ok" : v.decision === "rejected" ? "bad" : ""}">${esc({ approved: "Approved", changes: "Changes requested", rejected: "Rejected" }[v.decision])}</span>` : (v.version === a.currentVersion ? `<span class="mb-chip warn">Ready to review</span>` : `<span class="mb-chip">Replaced</span>`);
      return `<button class="rv-ver ${v.version === st.v ? "on" : ""}" data-ver="${v.version}" aria-current="${v.version === st.v}">
        <span class="rv-vnum">v${v.version}</span>
        <span class="grow rv-main"><span class="rv-note">${v.note ? MB.u(noteOf(v.note)) : `<span class="mb-sub">No note</span>`}</span>
          ${v.comment ? `<span class="rv-vcomment">Your comment: ${esc(v.comment)}</span>` : ""}
          <span class="mb-sub">${esc(MB.when(v.createdAt))}</span></span>
        <span class="rv-chips">${wf(v.stage)}${d}</span></button>`;
    }).join("");
  }

  function $id(id) { return document.getElementById(id); }

  async function decide(decision) {
    const file = isFile(), bd = boardish();
    const comment = (document.getElementById("rv-asktext")?.value ?? st.text).trim();
    st.text = comment;
    const pins = st.drafts.filter((d) => d.text);
    if (decision === "changes" && !comment && !pins.length) {
      st.error = "Say what to change first, or pin a comment.";
      paintAsk(); $id("rv-asktext")?.focus();
      return;
    }
    if (decision === "approve" && pins.length) { MB.toast(`${pins.length === 1 ? "One comment is" : `${pins.length} comments are`} not sent yet. Ask for changes, or remove ${pins.length === 1 ? "it" : "them"} first.`); return; }
    st.busy = true; st.error = ""; paintActions(); paintTools(); paintAsk();
    const id = st.art.id;
    let ok = false;
    try {
      const body = { version: st.v, decision, comment };
      if (decision === "changes" && pins.length) { body.comments = pins.map((d) => ({ x: d.x, y: d.y, text: d.text })); body.view = pins[0].view || st.mode; }
      await MB.api("POST", `/api/artifacts/${id}/decide`, body);
      ok = true;
      // The Bot hears after a short hold, so the owner can take it back (pins sent with it go too).
      const said = { approve: "Approved. The Bot hears in a few seconds.", changes: "Sent. The Bot will publish a new version.", reject: "Rejected. Any refresh stopped." }[decision];
      const takeBack = async () => {
        try { await MB.api("POST", `/api/artifacts/${id}/undo`); MB.toast("Taken back. Nothing was sent."); }
        catch (e) { MB.toast(e.message || "It is too late to take it back."); }
        st.decided.delete(id);
        if (bd) { st.rmode = "review"; host.dataset.built = ""; }
        if (file && active()) { st.done = false; host.dataset.built = ""; if (st.id !== id) showFile(id, -1); else await loadDetail(id); }
        else if (st.art && st.art.id === id) await loadDetail(id);
        loadList();
      };
      if (MB.undoToast) MB.undoToast(said, takeBack, file ? 8000 : 9000); else MB.toast(said);
      st.text = ""; st.ask = null;
      if (decision === "changes" || decision === "reject") { st.drafts = []; st.cmode = false; }
      if (bd) { st.rmode = "view"; st.panel = null; if (host) host.dataset.built = ""; } // decided: back to the clean board
    } catch (e) { st.error = e.message || "That didn't work. Try again."; if (bd) MB.toast(st.error, { kind: "error" }); }
    st.busy = false;
    if (ok && file && st.queue) { st.decided.add(id); advance(id); loadList(); return; }
    paintAsk();
    await loadDetail(st.art.id);
    loadList();
  }

  // After a verdict in a queue: the next file slides in; after the last one, "All reviewed".
  function advance(fromId) {
    const q = st.queue, i = q.indexOf(fromId);
    const left = (id) => !st.decided.has(id);
    const next = q.slice(i + 1).find(left) ?? q.slice(0, i).find(left);
    if (next == null) { st.done = true; paintDone(); return; }
    showFile(next, q.indexOf(next) > i ? 1 : -1);
  }
  function paintDone() {
    host.dataset.built = "done";
    const n = st.decided.size;
    host.innerHTML = `<div class="rv-page rv-alldone"><div class="rv-done" role="status"><span class="rv-donecheck" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg></span>
      <h2>All reviewed</h2><p class="mb-sub">${n === 1 ? "One file" : `${n} files`} decided. Nothing is waiting for you in the Library.</p>
      <button class="mb-btn primary" data-back>${MB.t("Back to {0}", esc(backName()))}</button></div></div>`;
  }

  // A comment on the whole board (no spot): its editor shows under the tools.
  function paintWhole() {
    if (boardish()) return paintComposer();
    const d = st.drafts.find((x) => x.editing && x.whole), el = $id("rv-send");
    if (!el) return;
    if (!d) return paintSend();
    el.innerHTML = `<div class="rv-sendbar rv-whole"><textarea id="rv-pintext" data-mic maxlength="${MAX_COMMENT}" rows="2" placeholder="A comment on the whole ${what()}"></textarea>
      <div class="rv-btns"><button class="mb-btn" data-pdel>Remove</button><button class="mb-btn primary" data-pok>Add</button></div></div>`;
    $id("rv-pintext")?.focus();
  }
  async function closeComment(cid, closed) {
    try { await MB.api("POST", `/api/artifact-comments/${cid}/close`, { closed }); } catch (e) { MB.toast(e.message || "Couldn't change that."); }
    st.comments = await MB.api("GET", `/api/artifacts/${st.art.id}/comments`).catch(() => st.comments);
    paintPins(); paintComments();
  }
  async function reopenArt() {
    st.busy = true; paintActions();
    try { await MB.api("POST", `/api/artifacts/${st.art.id}/reopen`); MB.toast("Restored. It is ready to review again."); } catch (e) { st.error = e.message || "Couldn't restore it."; if (boardish()) MB.toast(st.error, { kind: "error" }); }
    st.busy = false;
    await loadDetail(st.art.id);
    loadList();
  }

  async function archiveArt(on) {
    const a = st.art;
    if (!a) return;
    try { await MB.api("POST", `/api/artifacts/${a.id}/${on ? "archive" : "unarchive"}`); } catch (e) { MB.toast(e.message || "Couldn't do that."); return; }
    st.menu = false;
    const undo = async () => { await MB.api("POST", `/api/artifacts/${a.id}/${on ? "unarchive" : "archive"}`).catch(() => {}); await loadList(); MB._emit({ type: "reviewList" }); };
    MB.live?.dropArchived?.();
    if (on) { list = list.filter((x) => x.id !== a.id); closeArtifact(); if (MB.undoToast) MB.undoToast(`Archived ${a.title}`, undo); else MB.toast(`Archived ${a.title}`); }
    else { MB.toast("Brought back."); await loadDetail(a.id); }
    loadList();
  }

  async function deleteArtifact() {
    const a = st.art;
    if (!a) return;
    st.busy = true; paintActions();
    try { await MB.api("DELETE", `/api/artifacts/${a.id}`); } catch (e) { st.busy = false; st.confirmDel = false; st.error = e.message || "Couldn't delete that."; paintActions(); return; }
    st.busy = false; st.confirmDel = false;
    list = list.filter((x) => x.id !== a.id);
    const wasFile = a.kind === "file";
    st.id = null; st.art = null; st.menu = false;
    if (wasFile && backTo() !== "code") location.hash = "view=library"; else goBack(backTo()); // a file opened from a project goes back to that project
    MB.refresh();
    MB._emit({ type: "reviewList" });
    const undo = async () => { await MB.api("POST", `/api/artifacts/${a.id}/restore`); await loadList(); MB.toast(`Restored ${a.title}`); };
    if (MB.undoToast) MB.undoToast(`Deleted ${a.title}`, undo); else MB.toast(`Deleted ${a.title}`);
  }

  // ---- page -------------------------------------------------------------------------
  MB.view({
    id: "review", title: "Review", group: "main", order: 15, icon: ICON, nav: false, layout: "full", // opens from cards, the Today list and #view=review&a=<id>
    badge: () => pendingCount() || "",
    render(el) {
      host = el;
      el.dataset.built = "";
      const id = hashId();
      if (id) {
        if (id !== st.id || st.stale || nextQueue) begin(id);
        paintDetail(); loadDetail(id);
      } else { st.id = null; st.queue = null; paintList(); loadList(); }
      if (el.dataset.rvWired) return;
      el.dataset.rvWired = "1";
      el.addEventListener("click", (e) => {
        if (MB.state.view !== "review") return; // the page body is shared with the other pages
        const t = e.target.closest("button");
        if (!t) return;
        if (t.dataset.filter) { st.filter = t.dataset.filter; paintList(); return; }
        if (t.dataset.open) { location.hash = `view=review&a=${t.dataset.open}`; return; }
        if (t.matches("[data-back]")) { closeArtifact(); return; }
        if (t.matches("[data-rail-fold]")) { setRail(!railOff, true); return; }
        if (t.dataset.mode) { st.mode = t.dataset.mode; st.openPin = null; st.drafts = st.drafts.filter((d) => d.text); paintBar(); paintStage(); paintComments(); return; }
        if (t.dataset.ver) { const was = boardish(); st.v = +t.dataset.ver; if (boardish() !== was) { st.error = ""; st.openPin = null; paintDetail(); return; } st.error = ""; if (st.changesOn) loadChanges(); st.openPin = null; st.ask = null; paintHead(); paintChecked(); paintAsk(); paintTools(); paintBar(); paintStage(); paintChanged(); paintActions(); paintHistory(); paintComments(); return; }
        if (t.matches("[data-latest]")) { st.v = st.art.currentVersion; paintDetail(); return; }
        if (t.dataset.rmode) { st.rmode = t.dataset.rmode; st.cmode = false; st.ask = null; st.menu = false; st.panel = null; st.openPin = null; host.dataset.built = ""; paintDetail(); return; }
        if (t.matches("[data-rb-panel]")) { st.panel = !st.panel; paintPanel(); setTimeout(() => { if (!isSheet()) fit(); }, 0); return; }
        if (t.dataset.ctab) { st.ctab = t.dataset.ctab; st.openPin = null; paintPins(); paintPanel(); return; }
        if (t.matches("[data-rb-menu]")) { openBoardMenu(t); return; }
        if (t.matches("[data-bvsend]")) { sendAll(); return; }
        if (t.dataset.dremove != null) { st.drafts.splice(+t.dataset.dremove, 1); paintPins(); paintSend(); return; }
        if (t.matches("[data-dlcsv]")) { downloadCsv(); return; }
        if (t.matches("[data-export]")) { (ver()?.format === "md" && st.art.type !== "presentation" && MB.docDownload ? MB.docDownload : MB.exportMenu)(t, st.art.id, st.v); return; }
        if (t.matches("[data-archive]")) { archiveArt(true); return; }
        if (t.matches("[data-unarchive]")) { archiveArt(false); return; }
        if (t.matches("[data-del]")) { st.confirmDel = true; paintActions(); return; }
        if (t.matches("[data-del-no]")) { st.confirmDel = false; paintActions(); return; }
        if (t.matches("[data-del-yes]")) { deleteArtifact(); return; }
        if (t.matches("[data-cmt]")) {
          if (railOff && isFile() && !isSheet()) setRail(false, false); // comments live in the panel
          st.cmode = !st.cmode; st.openPin = null; if (st.cmode && st.ask) { st.ask = null; paintAsk(); } st.drafts = st.drafts.filter((d) => d.text); paintTools(); paintPins();
          if (boardish()) { if (st.cmode && cardOnly()) { st.cmode = false; st.drafts.push({ x: null, y: null, text: "", editing: true, whole: true }); } paintComposer(); if (st.cmode && MB.narrow() && st.panel) { st.panel = false; paintPanel(); } }
          return;
        }
        if (t.matches("[data-cwhole]")) { st.drafts.push({ x: null, y: null, text: "", editing: true, whole: true }); paintPins(); paintWhole(); return; }
        if (t.matches("[data-pok]")) { addDraftText(); return; }
        if (t.matches("[data-pdel]")) { st.drafts = st.drafts.filter((x) => !x.editing); if (boardish()) st.cmode = false; paintPins(); paintSend(); paintWhole(); return; }
        if (t.matches("[data-csend]")) { sendComments(); return; }
        const cc = e.target.closest("[data-cclose]");
        if (cc) { closeComment(+cc.dataset.cclose, cc.dataset.closed !== "1"); return; }
        if (t.dataset.cview) { if (t.dataset.cview === "desktop" || t.dataset.cview === "phone") { st.mode = t.dataset.cview; st.openPin = `c${t.dataset.cid}`; st.drafts = st.drafts.filter((d) => d.text); paintBar(); paintStage(); paintComments(); } return; }
        if (t.dataset.pin) {
          st.openPin = st.openPin === t.dataset.pin ? null : t.dataset.pin; paintPins();
          if (boardish()) {
            const c = st.comments.find((x) => `c${x.id}` === st.openPin);
            if (c) st.ctab = c.closed ? "done" : "open";
            if (st.openPin && !st.panel) { st.panel = true; setTimeout(() => { if (!isSheet()) fit(); }, 0); }
            paintPanel();
            if (st.openPin) {
              const fromList = !!t.closest("#rv-comments"), pin = document.querySelector(`.rv-pin[data-pin="${st.openPin}"]`), row = document.querySelector(`#rv-comments [data-pin="${st.openPin}"]`);
              if (fromList) pin?.scrollIntoView?.({ block: "center", inline: "center", behavior: "smooth" }); else row?.scrollIntoView?.({ block: "nearest", behavior: "smooth" });
            }
          }
          if (st.openPin && !boardish()) document.querySelector(`.rv-pin[data-pin="${st.openPin}"]`)?.scrollIntoView?.({ block: "center", behavior: "smooth" });
          return;
        }
        if (t.matches("[data-changes]")) { toggleChanges(); return; }
        if (t.matches("[data-reopen]")) { reopenArt(); return; }
        if (t.matches("[data-ask-go]")) { decide(st.ask); return; }
        if (t.matches("[data-ask-no]")) { closeAsk(); return; }
        if (t.matches("[data-qprev]")) { go(-1); return; }
        if (t.matches("[data-qnext]")) { go(1); return; }
        if (t.dataset.act) { if (t.dataset.act !== "approve") openAsk(t.dataset.act); else decide(t.dataset.act); }
      });
      // Comment mode: a tap on the layer over the board places a draft pin.
      el.addEventListener("click", (e) => {
        if (MB.state.view !== "review" || !st.cmode) return;
        const layer = e.target.closest(".rv-pins");
        if (!layer || e.target.closest(".rv-pin, .rv-pbub")) return;
        if (layer.id === "rv-spins") addSheetDraft(e); else addDraftAt(e, layer);
      });
      el.addEventListener("input", (e) => {
        if (e.target.id === "rv-text" || e.target.id === "rv-asktext" || e.target.id === "bv-text") st.text = e.target.value;
        if (e.target.id === "bv-text" || e.target.id === "rv-pintext") grow(e.target);
        if (e.target.id === "bv-text") $id("bv-dock")?.querySelector(".k-send")?.classList.toggle("ready", !!e.target.value.trim());
      });
      el.addEventListener("change", (e) => { if (e.target.id === "bv-ver") { st.v = +e.target.value; st.error = ""; st.openPin = null; st.drafts = st.drafts.filter((d) => d.text); paintDetail(); } });
      el.addEventListener("toggle", (e) => { if (e.target.classList?.contains("bv-fold")) st.foldOpen = e.target.open; }, true);
      el.addEventListener("keydown", (e) => {
        if (e.target.id === "rv-asktext" && e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); decide(st.ask); return; } // Enter sends, Shift+Enter is a new line
        const enter = e.key === "Enter" && !e.shiftKey && !e.isComposing && !matchMedia("(pointer: coarse)").matches; // on a phone, Return is a new line; the button sends
        if (enter && e.target.id === "rv-pintext" && boardish()) { e.preventDefault(); addDraftText(); return; }
        if (enter && e.target.id === "bv-text") { e.preventDefault(); sendAll(); return; }
        if (e.key === "Escape" && boardish() && st.drafts.some((d) => d.editing)) { e.preventDefault(); st.drafts = st.drafts.filter((d) => !d.editing); st.cmode = false; paintPins(); paintComposer(); return; }
        if (e.key === "Escape" && st.cmode) { e.preventDefault(); st.cmode = false; st.drafts = st.drafts.filter((d) => d.text); paintTools(); paintPins(); if (boardish()) paintComposer(); }
      });
      // Phone: swipe left or right to go between the files of a queue.
      let t0 = null;
      el.addEventListener("touchstart", (e) => { t0 = st.queue && isFile() && e.touches.length === 1 && e.target.closest("#rv-stage-wrap") && !e.target.closest("#rv-sheetwrap") ? { x: e.touches[0].clientX, y: e.touches[0].clientY } : null; }, { passive: true });
      el.addEventListener("touchend", (e) => {
        if (!t0 || st.cmode || st.ask) { t0 = null; return; }
        const t = e.changedTouches[0], dx = t.clientX - t0.x, dy = t.clientY - t0.y; t0 = null;
        if (Math.abs(dx) > 70 && Math.abs(dx) > Math.abs(dy) * 2) go(dx < 0 ? 1 : -1);
      }, { passive: true });
    },
  });

  // Keys on a laptop while a file is under review: A approve, C comment, H ask for changes, X reject, arrows between files, Esc back.
  document.addEventListener("keydown", (e) => {
    if (MB.state.view !== "review" || !active() || !isFile() || st.done || e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    const typing = e.target.closest?.("input, textarea, select, [contenteditable], .mb-mic");
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    if (k === "Escape") {
      if (st.ask) closeAsk();
      else if (st.drafts.some((d) => d.editing)) { st.drafts = st.drafts.filter((d) => !d.editing); paintPins(); paintSend(); paintWhole(); }
      else if (st.cmode) { st.cmode = false; st.drafts = st.drafts.filter((d) => d.text); paintTools(); paintPins(); }
      else if (!typing) leaveFile();
      else return;
      e.preventDefault(); return;
    }
    if (typing) return;
    if (e.key.startsWith("Arrow") && e.target.closest?.("#rv-sheetwrap")) return; // arrows scroll the table, they don't change file
    const tb = (sel) => document.querySelector(`#rv-tools ${sel}`);
    if (k === "a") { if (tb('[data-act="approve"]:not(:disabled)')) decide("approve"); }
    else if (k === "h") { if (tb('[data-act="changes"]:not(:disabled)')) openAsk("changes"); }
    else if (k === "x") { if (tb('[data-act="reject"]:not(:disabled)')) openAsk("reject"); }
    else if (k === "c") {
      if (!tb("[data-cmt]:not(:disabled)")) return;
      st.cmode = !st.cmode; st.openPin = null; if (st.cmode) { st.ask = null; paintAsk(); } st.drafts = st.drafts.filter((d) => d.text); paintTools(); paintPins();
      if (st.cmode) document.querySelector("#rv-send [data-cwhole]")?.focus();
    }
    else if (k === "ArrowLeft") go(-1);
    else if (k === "ArrowRight") go(1);
    else return;
    e.preventDefault();
  });

  // Follow the address (deep links, Back, and links from chat cards and the waiting list).
  addEventListener("hashchange", () => {
    if (MB.state.view !== "review") { if (st.id && (st.art?.kind === "file" || st.queue)) st.stale = true; return; } // leaving: the next visit starts fresh
    if (!active()) return;
    const id = hashId();
    if (id && id !== st.id) openArtifact(id);
    else if (!id && st.id) { st.id = null; st.art = null; st.queue = null; paintList(); loadList(); } // the address went to the list
  });

  MB.on("artifact", (e) => {
    loadList();
    if (!st.id || st.busy || e.id !== st.id || MB.state.view !== "review") return;
    // Deleted somewhere else (another tab, the phone): it is gone for reading, so say so instead of asking for it (a 404).
    // Restore sends a plain event, and the page loads it again.
    if (e.deleted) { st.art = null; st.error = "This was deleted. It is in the Trash for 30 days."; paintDetail(); return; }
    loadDetail(st.id);
  });
  MB.on("resync", loadList);
  MB.on("boardComment", async (e) => {
    if (!st.art || e.id !== st.art.id || MB.state.view !== "review") return;
    st.comments = await MB.api("GET", `/api/artifacts/${st.art.id}/comments`).catch(() => st.comments);
    paintPins(); paintComments();
  });
  // Belt and braces: a new or changed review card in a chat also reloads the list, in case an "artifact" event was missed.
  MB.on("message", (e) => { if (e.message?.question?.artifact) loadList(); });

  // ---- chat card --------------------------------------------------------------------
  function cardStatus(a) {
    const live = list.find((x) => x.id === a.id);
    if (live && live.currentVersion > a.version && a.status === "pending") return "superseded";
    return a.status;
  }
  MB.card({
    id: "artifact",
    match: (m) => !!m.question?.artifact,
    render(m) {
      const a = m.question.artifact, status = cardStatus(a);
      return `<div class="mb-artifact rv-card" data-status="${esc(status)}">
        <div class="rv-card-tag">Review · ${esc(typeName(a.type))}</div>
        <div class="rv-card-title">${esc(a.title)}</div>
        <div class="rv-card-meta"><span class="mb-chip">Version ${a.version}</span>${wf(a.stage)}${chip(status)}</div>
        ${status === "deleted" ? "" : `<div class="rv-card-actions"><button class="mb-btn ${status === "pending" ? "primary" : ""}" data-open-review="${a.id}">Open review</button></div>`}
      </div>`;
    },
    onClick(e, m) {
      const b = e.target.closest("[data-open-review]");
      if (b) location.hash = `view=review&a=${b.dataset.openReview}`;
    },
  });

  // ---- for other pages (Today, Library) ---------------------------------------------
  // Live event: MB.on("reviewList", fn) fires after the artifact list loads or changes, so a page that
  // shows MB.review.recent() can redraw.
  const IMG = new Set(["png", "jpg", "webp", "gif", "svg"]);
  const thumbOf = (a) => a.thumb || (IMG.has(a.format) ? `${rawUrl(a.id, a.currentVersion)}?raw=1` : null);
  // File results (kind "file", handed in with botctl hand-in): what the Library shows. `queue()` is the "To review" row, oldest first.
  const fileOf = (a) => ({ id: a.id, type: a.type, title: a.title, botId: a.botId, state: a.state, status: a.status, format: a.format, version: a.currentVersion, versions: a.versions, jobId: a.jobId, projectId: a.projectId,
    openComments: a.openComments, checked: a.checked || [], updatedAt: a.updatedAt, createdAt: a.createdAt, thumb: thumbOf(a) });
  const files = () => list.filter((a) => a.kind === "file").map(fileOf);
  // The frame rules, for other pages that show a web page the way a Board does (the Library).
  MB.frameRules = { sandbox: SANDBOX, paint: PAINT };
  MB.review = {
    // open(id) opens the review; open(id, ids) opens it as "1 of N" through those files.
    // `home` says where Back returns when the file did not come from there: "library" for a document, or a page id such as "make" for a design.
    open(id, ids, home) {
      id = +id;
      if (Array.isArray(ids) && ids.length > 1 && ids.map(Number).includes(id)) nextQueue = ids.map(Number); else nextQueue = null;
      fromLib = MB.state.view === "library";
      fromView = MB.state.view && MB.state.view !== "review" ? MB.state.view : null;
      if (home === "library") { fromLib = true; fromView = null; } else if (home) { fromLib = false; fromView = home; }
      if (location.hash === `#view=review&a=${id}` && MB.state.view === "review") { if (nextQueue) openArtifact(id); return; }
      if (id === st.id && fromView) { st.origin = fromView; fromView = null; }
      location.hash = `view=review&a=${id}`;
    },
    thumb(id) { const a = list.find((x) => x.id === +id); return a ? thumbOf(a) : null; },
    recent(n = 12) {
      if (!loaded) { loadList(); return []; }
      return list.slice(0, n).map((a) => ({ kind: a.kind, id: a.id, title: a.title, type: a.type, stage: a.stage, status: a.status, version: a.currentVersion, botId: a.botId, updatedAt: a.updatedAt, thumb: thumbOf(a) }));
    },
    loaded: () => loaded,
    files,
    // What waits for you, oldest first (the server's `order=oldest`: updatedAt, then id).
    queue: () => files().filter((f) => f.state === "review").sort((p, q) => p.updatedAt - q.updatedAt || p.id - q.id),
    reload: () => loadList(),
    // The small door the Whiteboard part (whiteboard.js) uses on the open board.
    wb: { art: () => st.art, version: () => st.v, fit: () => fitSoon(), paintBar: () => { if (st.art) paintBar(); }, reload: () => loadDetail(st.id, false) },
    // Draws the open file again from the server (a Doc was edited or changed), at its newest version.
    refreshOpen: () => (st.id ? loadDetail(st.id, false) : Promise.resolve()),
    mdPage: (text) => mdPage(text), // the same clean Markdown page, for the preview sheet
    // A rejected file back on the shelf, ready to review again.
    async restore(id) { await MB.api("POST", `/api/artifacts/${+id}/reopen`); await loadList(); },
  };

  loadList();
})();
