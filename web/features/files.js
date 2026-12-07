// MegaBots feature: files. Upload with the paperclip, file chips in chat, and the Library page.
(() => {
  const MAX_BYTES = 500 * 1024 * 1024; // any kind of file
  const BIG_BYTES = 50 * 1024 * 1024; // from here the app offers to delete the file after use
  const MAX_FILES = 5;
  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      bToday: "Today",
      bYesterday: "Yesterday",
      bWeek: "Last 7 days",
      bMonth: "This month",
      bOlder: "Older",
    },
    es: {
      bToday: "Hoy",
      bYesterday: "Ayer",
      bWeek: "Últimos 7 días",
      bMonth: "Este mes",
      bOlder: "Anteriores",
    },
  };

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es" (same as features/accounts.js). Callers escape any vars they pass in. ----
  const lang = () => {
    let l = "";
    try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = (T[lang()][key] ?? T.en[key] ?? key);
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };
  // One quiet word per type: the same chip words as Boards (Doc, Sheet, Slides, Design, Dashboard); PDF, Image and Other stay for files that are none of those.
  const KINDS = [["all", "All"], ["doc", "Doc"], ["sheet", "Sheet"], ["slides", "Slides"], ["pdf", "PDF"], ["image", "Image"], ["video", "Video"], ["audio", "Audio"], ["other", "Other"]];
  const KIND_WORD = { doc: "Doc", sheet: "Sheet", slides: "Slides", pdf: "PDF", image: "Image", video: "Video", audio: "Audio", other: "File" };
  const ICONS = {
    image: '<path d="M4 5h16v14H4z"/><circle cx="9" cy="10" r="1.6"/><path d="M4 17l5-4 4 3 3-2 4 3"/>',
    pdf: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/><path d="M9 14h6M9 17h4"/>',
    sheet: '<path d="M4 5h16v14H4z"/><path d="M4 10h16M4 15h16M10 5v14"/>',
    doc: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/><path d="M9 12h6M9 15h6M9 18h4"/>',
    slides: '<path d="M3 5h18v11H3z"/><path d="M12 16v4M8 20h8"/>',
    video: '<path d="M4 5h16v14H4z"/><path d="M10 9.5v5l4.5-2.5z"/>',
    audio: '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>',
    other: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>',
  };
  const icon = (kind, size = 22) => `<svg class="mbf-icon" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${ICONS[kind] || ICONS.other}</svg>`;

  const size = (n) => (n < 1024 ? `${n} B` : n < 1048576 ? `${Math.round(n / 1024)} KB` : `${(n / 1048576).toFixed(1)} MB`);
  const url = (f) => `/api/files/${f.id}`;


  // ---- Preview sheet: video, audio, text, Markdown, CSV and JSON open in the app. Word and the like still download. ----
  const EXT = (n) => (String(n).split(".").pop() || "").toLowerCase();
  const PV = { pdf: ["pdf"], video: ["mp4", "webm", "mov", "m4v"], audio: ["mp3", "wav", "m4a", "ogg", "aac"], csv: ["csv", "tsv"], office: ["docx", "xlsx", "pptx", "doc", "xls", "ppt", "odt", "odp"], page: ["html", "htm"], text: ["txt", "md", "markdown", "json", "log", "yaml", "yml", "xml", "js", "ts", "py", "rs", "css", "sh"] };
  // Pictures, ODS and EPUB are opened by viewers.js; without it they keep their old behaviour.
  const pvKind = (n) => Object.keys(PV).find((k) => PV[k].includes(EXT(n))) || MB.viewers?.kindOf?.(n);
  // Library type of a plain file. The server calls a video or a sound "other"; the Library names them.
  const fKind = (f) => (f.kind === "other" && (pvKind(f.name) === "video" || pvKind(f.name) === "audio") ? pvKind(f.name) : f.kind);
  let pvFrom = null, pvUrl = null, pvPdf = null;
  const closePv = () => { MB.viewers?.cleanup?.(); MB.speech?.stop?.(); pvPdf = null; document.getElementById("mbf-pv")?.remove(); window.removeEventListener("keydown", pvKey, true); if (pvUrl) { URL.revokeObjectURL(pvUrl); pvUrl = null; } pvFrom?.focus?.({ preventScroll: true }); pvFrom = null; };
  const pvKey = (e) => { if (e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); closePv(); } };
  const MIME = { mp4: "video/mp4", webm: "video/webm", mov: "video/quicktime", m4v: "video/mp4", mp3: "audio/mpeg", wav: "audio/wav", m4a: "audio/mp4", ogg: "audio/ogg", aac: "audio/aac" };
  function csvTable(t, sep) {
    const rows = t.split(/\r?\n/).filter(Boolean).slice(0, 200).map((l) => l.split(sep));
    return `<div class="mbf-pv-tbl"><table>${rows.map((r, i) => `<tr>${r.map((c) => `<${i ? "td" : "th"}>${esc(c.replace(/^"|"$/g, ""))}</${i ? "td" : "th"}>`).join("")}</tr>`).join("")}</table></div>`;
  }
  // PDF: drawn page by page with the pinned pdf.js copy (served by the app, loaded only when a PDF is opened). Works on a phone, where a browser tab can't show one.
  let pdfLib = null;
  function loadPdfLib() {
    if (window.pdfjsLib) return Promise.resolve(window.pdfjsLib);
    return (pdfLib ||= new Promise((ok, no) => {
      const sc = document.createElement("script"); sc.src = "/vendor/pdf.min.js";
      sc.onload = () => { try { window.pdfjsLib.GlobalWorkerOptions.workerSrc = "/vendor/pdf.worker.min.js"; ok(window.pdfjsLib); } catch (e) { no(e); } };
      sc.onerror = () => { pdfLib = null; no(new Error("pdf.js")); };
      document.head.appendChild(sc);
    }));
  }
  // SECURITY, never remove: pdf.js 3.11.174 has CVE-2024-4367 (fixed in 4.2.67): a crafted PDF can run its own JavaScript in this page, which is
  // the app itself, through the font code. `isEvalSupported: false` closes that way in; `enableXfa: false` keeps the form engine off. A PDF may come from
  // the web or from someone else, so these two stay even after pdf.js is upgraded. tests/e2e/revisions.js checks they are passed.
  const PDF_OPTS = { isEvalSupported: false, enableXfa: false };
  async function showPdf(el, b, buf) {
    const lib = await loadPdfLib();
    const opts = { data: buf, ...PDF_OPTS };
    MB.pdfLastOptions = { isEvalSupported: opts.isEvalSupported, enableXfa: opts.enableXfa }; // read by the e2e check: what getDocument is given
    const doc = await lib.getDocument(opts).promise;
    if (document.getElementById("mbf-pv") !== el) return doc.destroy();
    pvPdf = doc; addListen(el, "pdf");
    const MAXP = 80, n = Math.min(doc.numPages, MAXP);
    b.innerHTML = `<div class="mbf-pdf" aria-label="${esc(doc.numPages)} pages"></div>${doc.numPages > MAXP ? `<p class="mb-sub mbf-pdf-cut">Only the first ${MAXP} pages are shown. Download the file to read the rest.</p>` : ""}`;
    const wrap = b.firstElementChild, slots = [];
    for (let i = 1; i <= n; i++) { const d = document.createElement("div"); d.className = "mbf-pdf-page"; d.dataset.page = i; d.innerHTML = `<span class="mb-sub">Page ${i}</span>`; wrap.appendChild(d); slots.push(d); }
    // Pages are drawn when they are within about three screens and let go when they are further away: a long PDF
    // would otherwise hold hundreds of MB of canvas and Android Chrome drops the tab.
    const release = (slot) => {
      if (!slot.dataset.done) return;
      try { slot._task?.cancel(); } catch { /* already finished */ }
      slot._task = null;
      const c = slot.querySelector("canvas");
      if (c) { slot.style.height = `${Math.round(c.getBoundingClientRect().height)}px`; c.width = 0; c.height = 0; c.remove(); } // 0 x 0 is what frees the memory on Android
      slot.innerHTML = `<span class="mb-sub">Page ${slot.dataset.page}</span>`;
      delete slot.dataset.done;
    };
    const draw = async (slot) => {
      if (slot.dataset.done) return; slot.dataset.done = "1";
      try {
        const page = await doc.getPage(+slot.dataset.page);
        const w = Math.max(200, wrap.clientWidth), base = page.getViewport({ scale: 1 }), scale = w / base.width;
        const vp = page.getViewport({ scale: scale * Math.min(window.devicePixelRatio || 1, 2) });
        const c = document.createElement("canvas"); c.width = Math.floor(vp.width); c.height = Math.floor(vp.height);
        c.style.width = "100%"; c.style.height = "auto"; c.setAttribute("role", "img"); c.setAttribute("aria-label", `Page ${slot.dataset.page}`);
        slot._task = page.render({ canvasContext: c.getContext("2d"), viewport: vp });
        await slot._task.promise;
        if (!slot.dataset.done) { c.width = 0; c.height = 0; return; } // let go while it was drawing
        slot.innerHTML = ""; slot.appendChild(c); slot.style.height = ""; slot.dataset.h = "1";
      } catch (err) {
        if (err?.name === "RenderingCancelledException") return; slot.innerHTML = `<span class="mb-sub">Page ${slot.dataset.page} can't be shown.</span>`; }
    };
    const io = new IntersectionObserver((es) => { for (const e of es) { if (e.isIntersecting) draw(e.target); else release(e.target); } }, { root: b, rootMargin: `${Math.max(1200, b.clientHeight * 3)}px 0px` });
    slots.forEach((s) => io.observe(s));
    const stop = new MutationObserver(() => { if (!document.getElementById("mbf-pv")) { io.disconnect(); stop.disconnect(); doc.destroy(); } });
    stop.observe(document.body, { childList: true });
  }
  // Listen: reads a document aloud with the Bot voice (speech.js). Only for text you read: Markdown, plain text, PDF. Not code, tables, pictures or video.
  const LISTEN_MAX = 20000;
  async function pdfWords(doc) {
    let out = "";
    for (let i = 1; i <= Math.min(doc.numPages, 30) && out.length < LISTEN_MAX; i++) {
      const tc = await (await doc.getPage(i)).getTextContent();
      out += tc.items.map((x) => x.str).join(" ") + "\n";
    }
    return out;
  }
  function addListen(el, kind) {
    const h = el.querySelector(".mbf-pv-h"); if (!h || h.querySelector(".mb-listen")) return;
    const b = document.createElement("button");
    b.type = "button"; b.className = "mb-btn mb-listen"; b.dataset.speakId = "viewer"; b.dataset.listen = "";
    b.innerHTML = '<span class="hd-listen-t">Listen</span>';
    b.addEventListener("click", async () => {
      let t = kind === "pdf" ? (pvPdf ? await pdfWords(pvPdf).catch(() => "") : "") : (el.querySelector(kind === "epub" ? ".vw-chapter" : ".mbf-pv-b")?.innerText || "");
      t = t.replace(/\s+/g, " ").trim().slice(0, LISTEN_MAX);
      if (!t) return MB.toast("Nothing here to read aloud.", { kind: "error" });
      MB.speech?.toggle?.("viewer", t);
    });
    h.insertBefore(b, h.querySelector("a.mb-btn"));
  }
  // Word, Excel and PowerPoint (and the older and ODF kinds): the server draws them as page pictures, the same ones the Review page shows.
  const SLIDES = /^(pptx|ppt|odp)$/;
  async function showOffice(el, b, id, name) {
    const live = () => document.getElementById("mbf-pv") === el;
    b.innerHTML = `<div class="rv-filecard mbf-wait" role="status"><span class="rv-spin" aria-hidden="true"></span><div class="mb-sub">Preparing the pages…</div></div>`;
    let r = null, why = "";
    try { const res = await fetch(`/api/files/${id}/pages`, { credentials: "same-origin" }); if (res.ok) r = await res.json(); } catch { /* the message below */ }
    if (!live()) return;
    if (!r || r.state !== "ready" || r.kind !== "pages" || !(r.count > 0)) {
      why = r?.reason === "size" ? "This file is too big to show here. Use Download." : "This file can't be shown here. Use Download to open it in another app.";
      b.innerHTML = `<p class="mb-sub mbf-pv-note" role="status">${why}</p>`;
      return;
    }
    const n = r.count, unit = SLIDES.test(EXT(name)) ? "Slide" : "Page";
    b.innerHTML = `<div class="rv-stage file pages mbf-office${unit === "Slide" ? " slides" : ""}">${Array.from({ length: n }, (_, i) => `<figure class="rv-pgf"><div class="rv-pg"><img src="/api/files/${id}/pages/${i + 1}.png" alt="${MB.t(unit)} ${MB.t("{0} of {1}", i + 1, n)}" decoding="async"></div><figcaption class="mb-sub rv-pgno">${MB.t(unit)} ${MB.t("{0} of {1}", i + 1, n)}</figcaption></figure>`).join("")}${r.capped ? `<p class="mb-sub rv-cut">Only the first ${n} pages are shown. Download the file to read the rest.</p>` : ""}</div>`;
    b.querySelectorAll("img").forEach((im) => im.addEventListener("error", () => { im.closest(".rv-pg")?.replaceChildren(Object.assign(document.createElement("span"), { className: "mb-sub mbf-pv-note", textContent: "This page can't be shown." })); }, { once: true }));
  }
  // A web page (.html): drawn as the page, in the same sandboxed frame a Board uses (the rules live in artifacts.js: MB.frameRules). "View source" shows the text.
  function showPage(el, b, id, name, href) {
    const rules = MB.frameRules || { sandbox: "allow-scripts allow-popups allow-popups-to-escape-sandbox", paint: /Windows/i.test(navigator.userAgent || "") ? "?paint=safe" : "" };
    b.classList.add("mbf-page");
    const h = el.querySelector(".mbf-pv-h"), tog = document.createElement("button");
    tog.type = "button"; tog.className = "mb-btn"; tog.textContent = "View source";
    h?.insertBefore(tog, h.querySelector("a.mb-btn"));
    let source = false, text = null;
    const draw = async () => {
      if (document.getElementById("mbf-pv") !== el) return;
      tog.textContent = source ? "View page" : "View source";
      if (!source) {
        b.innerHTML = `<div class="rv-stage file site mbf-site"><iframe aria-label="${esc(name)}" sandbox="${rules.sandbox}" referrerpolicy="no-referrer" src="/api/files/${id}/page${rules.paint}"></iframe></div>`;
        const stage = b.firstElementChild, f = stage.querySelector("iframe");
        // Hidden until it has loaded (visibility, never opacity), then shown once and redrawn once: the Board frame rules.
        const show = () => { if (stage.classList.contains("ready")) return; stage.classList.add("ready"); requestAnimationFrame(() => { f.style.width = "calc(100% - 1px)"; requestAnimationFrame(() => requestAnimationFrame(() => { f.style.width = ""; })); }); };
        f.addEventListener("load", show, { once: true }); setTimeout(show, 1800);
        return;
      }
      b.innerHTML = `<pre class="mbf-pv-pre" translate="no">Loading...</pre>`;
      if (text === null) {
        try { const r = await fetch(href, { credentials: "same-origin" }); text = r.ok && !(+r.headers.get("content-length") > 2 * 1024 * 1024) ? (await r.text()).slice(0, 200000) : false; } catch { text = false; }
      }
      if (document.getElementById("mbf-pv") !== el || !source) return;
      b.innerHTML = text === false ? `<p class="mb-sub mbf-pv-note" role="status">This file can't be previewed. Use Download.</p>` : `<pre class="mbf-pv-pre" translate="no">${esc(text)}</pre>`;
    };
    tog.addEventListener("click", () => { source = !source; draw(); });
    draw();
  }
  async function openPreview(href, name, kind, from) {
    closePv();
    pvFrom = from || null;
    const el = document.createElement("div");
    el.id = "mbf-pv";
    el.innerHTML = `<div class="mbf-pv-win" role="dialog" aria-modal="true" aria-label="${esc(name)}"><div class="mbf-pv-h"><span class="mbf-pv-t">${esc(name)}</span><a class="mb-btn" href="${esc(href)}" download="${esc(name)}">Download</a><button type="button" class="mb-btn" data-pv-close>Close</button></div><div class="mbf-pv-b">Loading...</div></div>`;
    el.addEventListener("click", (e) => { if (e.target === el || e.target.closest("[data-pv-close]")) closePv(); });
    document.body.appendChild(el);
    window.addEventListener("keydown", pvKey, true);
    el.querySelector("[data-pv-close]")?.focus({ preventScroll: true });
    const b = el.querySelector(".mbf-pv-b");
    const fail = () => { if (document.getElementById("mbf-pv") === el) b.textContent = "This file can't be previewed. Use Download."; };
    if (!kind) return fail();
    // Pictures, video, sound, spreadsheets and books: viewers.js draws them in this same sheet.
    if (MB.viewers?.handles?.(kind)) { await MB.viewers.open({ kind, el, b, href, name, listen: addListen, from: pvFrom, isOpen: () => document.getElementById("mbf-pv") === el }); return; }
    const fileId = (String(href).match(/^\/api\/files\/(\d+)(?:[/?#]|$)/) || [])[1];
    if (kind === "office" && fileId) return showOffice(el, b, fileId, name);
    if (kind === "page" && fileId) return showPage(el, b, fileId, name, href);
    if (kind === "office") return fail();
    if (kind === "page") kind = "text"; // not a Library file: its source, as before
    try {
      const r = await fetch(href, { credentials: "same-origin" });
      if (!r.ok) throw 0;
      if (document.getElementById("mbf-pv") !== el) return;
      if (kind === "video" || kind === "audio") {
        r.body?.cancel?.();
        b.innerHTML = kind === "video" ? `<video controls playsinline preload="metadata"></video>` : `<audio controls preload="metadata"></audio>`;
        const m = b.firstElementChild; m.addEventListener("error", fail); m.src = href;
        return;
      }
      if (kind === "pdf") {
        if (+r.headers.get("content-length") > 25 * 1024 * 1024) { r.body?.cancel?.(); b.textContent = "This PDF is too large to show here. Download it to read it."; return; }
        await showPdf(el, b, await r.arrayBuffer());
        return;
      }
      if (+r.headers.get("content-length") > 2 * 1024 * 1024) throw 0;
      const t = (await r.text()).slice(0, 200000);
      b.innerHTML = kind === "csv" ? `<div translate="no">${csvTable(t, EXT(name) === "tsv" ? "\t" : ",")}</div>` : /^(md|markdown)$/.test(EXT(name)) && MB.review?.mdPage ? `<article class="rv-doc md mbf-pv-doc" translate="no">${MB.review.mdPage(t)}</article>` : /^(md|markdown)$/.test(EXT(name)) && MB.md ? `<div class="mbf-pv-md" translate="no">${MB.md(t)}</div>` : `<pre class="mbf-pv-pre">${esc(t)}</pre>`;
      b.querySelectorAll("a[href]").forEach((a) => { a.target = "_blank"; a.rel = "noopener noreferrer"; });
      if (/^(md|markdown|txt)$/.test(EXT(name))) addListen(el, "text");
    } catch { fail(); }
  }
  document.addEventListener("click", (e) => {
    // Library names and chips, and file links a Bot writes in chat or in a Sprint ([name](file:N), path chips): all open in the app, not as raw text in a tab.
    const a = e.target.closest('a.mbf-name, a.mbf-chip, a[data-vname], a.mb-fl[href^="/api/files/"]');
    if (!a || e.defaultPrevented || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey || e.button) return;
    const chat = a.classList.contains("mb-fl");
    const name = a.dataset.vname || (chat ? a.textContent.trim() : a.getAttribute("download") || a.querySelector(".mbf-name")?.textContent.trim()); // a file the browser can show has no download name; its chip still has its name
    const kind = name && !(/^(html|xml)$/.test(EXT(name)) && !chat && !a.hasAttribute("download")) && pvKind(name); // a page the browser can show opens as a page, not as its source
    if (!chat && name && !kind && /^(doc|docx|xls|xlsx|ppt|pptx)$/.test(EXT(name))) { a.title = `Download to open ${name}`; return; }
    if (!kind) return;
    e.preventDefault();
    openPreview(a.getAttribute("href"), name, kind, a);
  }, true);

  // Anyone can open a file in the sheet: MB.files.openViewer(href, name, kindOrNull, fromElement). A kind of null is worked out from the name.
  MB.files = Object.assign(MB.files || {}, { openViewer: (href, name, kind, from) => openPreview(href, name, kind || pvKind(name), from) });
  // How a file's link opens: a file the sheet can show stays in the app; one it can't, and a browser can show, opens as before; the rest download.
  const openAttrs = (f) => `data-vname="${esc(f.name)}" ${f.inline && pvKind(f.name) ? "" : f.inline ? 'target="_blank" rel="noopener"' : `download="${esc(f.name)}"`}`;

  // ---- Files by Bot, for chips in chat ----
  const byBot = {}; // botId -> [file]
  const artsBy = {}; // botId -> [board/library item], for "did this run make something?"
  const loading = new Set();
  // True when one of these messages produced a file for the Library or a board. The chat's green Done card shows only for such work.
  MB.madeSomething = (botId, msgIds) => {
    if (!(botId in byBot)) { loadBot(botId); return false; }
    const ids = new Set(msgIds.map(String));
    return byBot[botId].some((f) => ids.has(String(f.messageId))) || (artsBy[botId] || []).some((a) => ids.has(String(a.messageId)));
  };
  async function loadBot(botId) {
    if (loading.has(botId)) return;
    loading.add(botId);
    try {
      byBot[botId] = await MB.api("GET", `/api/files?bot=${encodeURIComponent(botId)}`);
      try { artsBy[botId] = ((await MB.api("GET", "/api/artifacts")) || []).filter((a) => a.botId === botId); } catch { artsBy[botId] = []; }
      MB.refresh();
    } catch (e) { console.warn("files", e); byBot[botId] = byBot[botId] || []; }
    loading.delete(botId);
  }

  MB.fileChip = (f) => chip(f);
  function chip(f) {
    const open = openAttrs(f);
    const thumb = f.kind === "image" && f.inline
      ? `<span class="mbf-thumb"><img src="${url(f)}" alt="${esc(f.name)}" loading="lazy"></span>`
      : `<span class="mbf-ico">${icon(fKind(f))}</span>`;
    return `<a class="mbf-chip" href="${url(f)}" ${open} data-file="${f.id}" title="${f.inline ? "Open" : "Download"} ${esc(f.name)}">
      ${thumb}<span class="mbf-meta"><span class="mbf-name" translate="no">${esc(f.name)}</span><span class="mbf-sub">${esc(size(f.size))} · ${f.inline ? "Open" : pvKind(f.name) ? "Preview" : /^(doc|docx|xls|xlsx|ppt|pptx)$/.test(EXT(f.name)) ? "Download to open" : "Download"}</span></span></a>`;
  }

  MB.messageExtra((m) => {
    if (!m || !m.botId) return "";
    if (!(m.botId in byBot)) { loadBot(m.botId); return ""; }
    const mine = byBot[m.botId].filter((f) => f.messageId === m.id);
    if (!mine.length) return "";
    const who = mine[0].source === "user" ? "user" : "bot";
    return `<div class="msg-row ${who} mbf-row">${mine.map(chip).join("")}</div>`;
  });

  MB.on("files", (e) => {
    if (e.botId && e.botId in byBot) { loading.delete(e.botId); loadBot(e.botId); }
    if (MB.state.view === "library") refreshLibrary();
  });

  // ---- Upload ----
  async function uploadOne(botId, file) {
    const res = await fetch(`/api/bots/${encodeURIComponent(botId)}/files`, {
      method: "POST",
      headers: { "X-Filename": encodeURIComponent(file.name), "Content-Type": "application/octet-stream" },
      body: file,
    });
    const data = await res.json().catch(() => ({}));
    if (res.ok) return data;
    if (res.status === 413) throw new Error("That file is over 500 MB.");
    if (res.status === 507) throw new Error("There is not enough room on the server for that file.");
    throw new Error(data.error || `The server said no (HTTP ${res.status}).`);
  }

  async function sendFiles(botId, list) {
    let files = [...list];
    if (!files.length) return;
    if (files.length > MAX_FILES) { MB.toast(`Only the first ${MAX_FILES} files are sent at once.`); files = files.slice(0, MAX_FILES); }
    let sent = 0, noticed = false;
    for (const f of files) {
      if (f.size > MAX_BYTES) { MB.toast(`${f.name} is over 500 MB, so it was skipped.`); continue; }
      if (f.size === 0) { MB.toast(`${f.name} is empty, so it was skipped.`); continue; }
      MB.toast(`Uploading ${f.name}...`, 60000);
      try { const r = await uploadOne(botId, f); sent++; noticed = MB.bigFileNotice(r, f) || noticed; } catch (e) { MB.toast(`Couldn't send ${f.name}. ${e.message}`, 6000); }
    }
    if (sent && !noticed) MB.toast(sent === 1 ? "File sent." : `${sent} files sent.`);
  }

  MB.composerAttach((botId) => {
    if (!botId) return;
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.hidden = true;
    input.setAttribute("data-mbf-input", "");
    document.body.appendChild(input);
    input.addEventListener("change", () => { sendFiles(botId, input.files).finally(() => input.remove()); });
    input.addEventListener("cancel", () => input.remove());
    input.click();
  });

  // Drag a file onto the chat to send it.
  const chat = document.querySelector("main.chat");
  if (chat) {
    chat.addEventListener("dragover", (e) => { if (e.dataTransfer?.types?.includes("Files")) { e.preventDefault(); chat.classList.add("mbf-drop"); } });
    chat.addEventListener("dragleave", (e) => { if (e.target === chat) chat.classList.remove("mbf-drop"); });
    chat.addEventListener("drop", (e) => {
      if (!e.dataTransfer?.files?.length) return;
      e.preventDefault();
      chat.classList.remove("mbf-drop");
      const id = MB.activeBot();
      if (id) sendFiles(id, e.dataTransfer.files);
    });
  }

  // ---- Delete, Undo and the Trash (shared with the Review page) ----
  // MB.undoToast(text, onUndo): a toast with an Undo button. Uses the app's toast element.
  MB.undoToast = (text, onUndo, ms = 8000, label = "Undo") => {
    const t = document.getElementById("toast");
    if (!t) return MB.toast(text);
    t.className = "toast mbf-undo-toast";
    t.setAttribute("role", "status");
    t.innerHTML = `<span>${esc(text)}</span><button type="button" class="mbf-undo" data-undo>${esc(MB.t(label))}</button>`;
    // On a laptop the notice sits in the middle of the chat column (the page beside the left list), not of the whole window.
    const colEl = innerWidth > 760 ? [...document.querySelectorAll("main .composer"), ...document.querySelectorAll("main")].find((el) => el.getBoundingClientRect().width > 0) : null; // skip hidden (zero-width) pages
    const col = colEl?.getBoundingClientRect() || null;
    if (col && col.width > 0) { t.style.setProperty("--toast-cx", `${Math.round(col.left + col.width / 2)}px`); t.style.setProperty("--toast-max", `${Math.round(col.width)}px`); }
    else { t.style.removeProperty("--toast-cx"); t.style.removeProperty("--toast-max"); }
    t.hidden = false;
    void t.offsetWidth;
    t.classList.add("show");
    t.onclick = (e) => {
      if (!e.target.closest("[data-undo]")) return;
      t.hidden = true; t.onclick = null;
      clearTimeout(MB._toastTimer);
      Promise.resolve().then(onUndo).catch((err) => MB.toast(err.message || "Couldn't undo that.", { kind: "error" }));
    };
    clearTimeout(MB._toastTimer);
    MB._toastTimer = setTimeout(() => { t.hidden = true; t.onclick = null; }, ms);
  };
  // After a big upload (50 MB or more): says how much room it takes and offers one tap to delete it for good.
  MB.bigFileNotice = (r, file) => {
    const id = r?.id, bytes = r?.size || file?.size || 0;
    if (!id || bytes < BIG_BYTES) return false;
    MB.undoToast(MB.t("{0} takes {1} on your server. Delete it when you're done?", r.name || file.name, size(bytes)), async () => {
      await MB.api("DELETE", `/api/files/${id}?forever=1`);
      MB.toast("File deleted.");
    }, 20000, "Delete");
    return true;
  };
  const goneBy = (ms) => MB.zone.fmt({ month: "short", day: "numeric" }, ms); // the owner's clock (Settings zone)

  // ---- Library ----
  const LAYOUT_KEY = "mb.library.layout";
  const readLayout = () => { try { return localStorage.getItem(LAYOUT_KEY) === "list" ? "list" : "grid"; } catch { return "grid"; } };
  const lib = { files: null, bot: "", kind: "all", state: "all", project: "", projects: [], q: "", el: null, error: "", confirm: null, view: "files", trash: null, trashCount: 0, layout: readLayout(), menu: null, heads: {} };
  const si = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const SI = {
    open: si('<path d="M14 4h6v6M20 4l-9 9M18 14v5H5V6h5"/>'),
    down: si('<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>'),
    chat: si('<path d="M4 5h16v11H9l-5 4z"/>'),
    search: si('<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4-4"/>'),
    doc: si('<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/><path d="M9 13h6M9 16h4"/>'),
    more: si('<circle cx="5" cy="12" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="19" cy="12" r="1.4"/>'),
    grid: si('<path d="M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"/>'),
    list: si('<path d="M4 6h16M4 12h16M4 18h16"/>'),
    check: si('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
    back: si('<path d="M10 7l-5 5 5 5M5 12h9a5 5 0 0 1 5 5v1"/>'),
    review: si('<path d="M4 5h16v11H9l-5 4z"/>'),
    filter: si('<path d="M4 6h16M7 12h10M10 18h4"/>'),
    play: si('<path d="M8 5.5v13l11-6.5z"/>'),
    trash: si('<path d="M4 7h16M10 4h4M6 7l1 13h10l1-13M10 11v6M14 11v6"/>'),
  };
  const rv = () => (typeof MB.review === "object" && MB.review ? MB.review : null);
  // Files the Bots handed in for review: the same list as the review page and Today (MB.review, from /api/artifacts).
  const results = () => { try { return rv()?.files ? rv().files() : []; } catch { return []; } };
  const waiting = () => { try { return rv()?.queue ? rv().queue() : []; } catch { return []; } };
  const RKIND = { image: ["png", "jpg", "webp", "gif", "svg"], pdf: ["pdf"], sheet: ["xlsx", "xls", "ods", "csv", "tsv", "numbers"], doc: ["docx", "doc", "odt", "md", "txt", "rtf", "pages"], slides: ["ppt", "pptx", "odp", "key"] };
  // A deck a Bot builds as one HTML file is type "presentation": it is Slides, not a page.
  const rKind = (r) => (r.type === "presentation" ? "slides" : Object.keys(RKIND).find((k) => RKIND[k].includes(r.format)) || "other");
  const rUrl = (r) => `/api/artifacts/${r.id}/v/${r.version}`;
  // "Go to the chat" on a Library item opens the Bot's chat with a removable "About" chip, so what you send says which item you mean.
  const aboutAttr = (kind, id, title, link) => ` data-about-kind="${esc(kind)}" data-about-id="${esc(id)}" data-about-title="${esc(title)}" data-about-link="${esc(link)}"`;
  const aboutR = (r) => aboutAttr((KIND_WORD[rKind(r)] || "File").toLowerCase() === "doc" ? "document" : (KIND_WORD[rKind(r)] || "File").toLowerCase(), r.id, r.title, `/api/artifacts/${r.id}`);
  const aboutF = (f) => aboutAttr((KIND_WORD[fKind(f)] || "File").toLowerCase() === "doc" ? "document" : (KIND_WORD[fKind(f)] || "File").toLowerCase(), "file:" + f.id, f.name, `/api/files/${f.id}`);
  const groupList = () => { try { return (MB.groups?.list?.() || []).filter((g) => g && g.id && g.name); } catch { return []; } };
  const huddleList = () => { try { return (MB.huddles?.list?.() || []).filter((h) => h && h.id && h.name); } catch { return []; } };
  const manyChats = () => groupList().length + huddleList().length > 0;
  // Pick a group chat or Huddle for the item: it opens with the same About chip. The chip waits in that chat's box until the page draws it.
  let pending = null;
  function pickChat(o) {
    pending = { kind: o.dataset.aboutKind, id: o.dataset.aboutId, title: o.dataset.aboutTitle, link: o.dataset.aboutLink };
    const row = (t, id, name) => `<button type="button" class="k-btn mbf-pickrow" data-about-to="${t}:${esc(id)}"><span class="ell">${esc(name)}</span></button>`;
    const g = groupList(), h = huddleList();
    MB.dialog({
      title: "Ask in…",
      body: `<div class="mbf-pick">${g.length ? `<div class="mb-sub">Group chats</div>${g.map((x) => row("groups", x.id, x.name)).join("")}` : ""}${h.length ? `<div class="mb-sub">Huddles</div>${h.map((x) => row("huddles", x.id, x.name)).join("")}` : ""}</div>`,
      actions: [{ label: "Cancel" }],
    });
  }
  document.addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-about-to]");
    if (!b || !pending) return;
    const [t, id] = b.dataset.aboutTo.split(":"), a = pending; pending = null;
    MB.closeMenu?.();
    MB.quote?.setAbout(`${t}:${id}`, a);
    (t === "groups" ? MB.groups : MB.huddles)?.open?.(id);
  });
  async function goToChat(o) {
    await MB.openBot(o.dataset.openChat);
    if (o.dataset.aboutId && MB.quote?.setAbout) MB.quote.setAbout(`bot:${o.dataset.openChat}`, { kind: o.dataset.aboutKind, id: o.dataset.aboutId, title: o.dataset.aboutTitle, link: o.dataset.aboutLink });
  }
  const STATE_WORD = { review: "To review", approved: "Approved", changes: "Changes asked", rejected: "Rejected" };

  async function refreshLibrary() {
    try { rv()?.reload?.(); } catch { /* the list arrives with the reviewList event */ }
    try { lib.files = await MB.api("GET", "/api/files"); lib.error = ""; } catch (e) { lib.error = e.message; if (!lib.files) lib.files = []; }
    await loadTrash();
    try { lib.projects = (await MB.api("GET", "/api/rooms")).filter((r) => r && r.id && r.name).map((r) => ({ id: r.id, name: r.name })); } catch { /* the filter just stays hidden */ }
    clearTimeout(soon);
    paint();
  }

  // Deleted files and deleted review items, newest first.
  async function loadTrash() {
    try {
      const [f, a] = await Promise.all([MB.api("GET", "/api/files?trash=1"), MB.api("GET", "/api/artifacts?trash=1")]);
      lib.trash = [
        ...f.map((x) => ({ kind: "file", id: x.id, name: x.name, botId: x.botId, deletedAt: x.deletedAt, purgeAt: x.purgeAt, sub: `${size(x.size)}` })),
        ...a.map((x) => ({ kind: "review", id: x.id, name: x.title, botId: x.botId, deletedAt: x.deletedAt, purgeAt: x.purgeAt, sub: `Review item · v${x.currentVersion}` })),
      ].sort((p, q) => q.deletedAt - p.deletedAt);
      lib.trashCount = lib.trash.length;
    } catch (e) { console.warn("trash", e); lib.trash = lib.trash || []; }
  }

  // A card in the grid is too small for the question and its two buttons: it opens as a dialog over the page instead.
  const gridConfirm = async (name, go) => { if (await MB.confirm({ title: MB.t("Delete {0}?", name), body: MB.t("It goes to the Trash for 30 days. You can undo it."), ok: MB.t("Delete"), cancel: MB.t("Cancel"), danger: true })) go(); };
  async function deleteFile(id) {
    const f = (lib.files || []).find((x) => x.id === id);
    lib.confirm = null;
    try { await MB.api("DELETE", `/api/files/${id}`); } catch (e) { MB.toast(e.message, { kind: "error" }); return paint(); }
    if (f) lib.files = lib.files.filter((x) => x.id !== id);
    lib.trashCount++;
    paint();
    MB.undoToast(`Deleted ${f?.name || "file"}`, async () => { await MB.api("POST", `/api/files/${id}/restore`); await refreshLibrary(); });
    loadTrash().then(() => { if (MB.state.view === "library") paint(); });
  }

  // Opening a file a Bot handed in is the review. From "To review" it goes one after another ("1 of 3").
  function openResult(id) {
    const ids = lib.qIds || [];
    try { rv()?.open?.(id, ids.includes(id) && (shelf().row.length || lib.state === "review") ? ids : undefined); } catch (err) { console.error(err); }
  }
  async function restoreResult(id) {
    try { await rv().restore(id); MB.toast("Restored. It is ready to review again."); } catch (e) { MB.toast(e.message || "Couldn't restore it.", { kind: "error" }); }
  }
  async function deleteResult(id) {
    const r = results().find((x) => x.id === id);
    lib.confirm = null;
    try { await MB.api("DELETE", `/api/artifacts/${id}`); } catch (e) { MB.toast(e.message, { kind: "error" }); return paint(); }
    rv()?.reload?.();
    MB.undoToast(`Deleted ${r?.title || "file"}`, async () => { await MB.api("POST", `/api/artifacts/${id}/restore`); rv()?.reload?.(); await refreshLibrary(); });
    loadTrash().then(() => { if (MB.state.view === "library") paint(); });
  }

  async function restoreTrash(kind, id) {
    const item = (lib.trash || []).find((x) => x.kind === kind && x.id === id);
    try { await MB.api("POST", `/api/${kind === "file" ? "files" : "artifacts"}/${id}/restore`); } catch (e) { return MB.toast(e.message, { kind: "error" }); }
    MB.toast(`Restored ${item?.name || "item"}`);
    await refreshLibrary();
  }

  function trashView() {
    const items = lib.trash || [];
    const rows = items.map((x) => {
      const b = MB.bot(x.botId);
      return `<div class="mb-row mbf-lib-row mbf-trash-row" data-trash-item="${x.kind}:${x.id}">
        <span class="mbf-ico">${x.kind === "file" ? icon("other", 18) : SI.doc}</span>
        <div class="grow"><span class="mbf-name" translate="no">${esc(x.name)}</span>
          <div class="mb-sub">${esc(b?.name || "Deleted Bot")} · ${esc(x.sub)} · Deleted ${esc(MB.when(x.deletedAt))} · Gone for good ${esc(goneBy(x.purgeAt))}</div></div>
        <button class="mb-btn" data-restore="${x.kind}:${x.id}">Restore</button></div>`;
    }).join("");
    return `<div class="mbf-lib mbf-trash">
      <div class="mbf-trash-head"><button class="mb-btn" data-back-lib>&larr; Library</button><div class="mbf-trash-title">Trash</div></div>
      <p class="mb-sub mbf-trash-note">Deleted files and review items stay here for 30 days, then they are gone for good.</p>
      ${items.length ? `<div class="d-card mbf-list">${rows}</div>` : empty("Trash is empty", "Things you delete show up here for 30 days.")}</div>`;
  }

  // What the shelf shows. A file the Bot handed in for review is a "result" (a tile with a state mark); the rest are plain files.
  const asResult = (r) => ({ result: true, key: `r${r.id}`, id: r.id, name: r.title, kind: rKind(r), botId: r.botId, at: r.updatedAt, projectId: r.projectId, state: r.state, r });
  const asPlain = (f) => ({ result: false, key: `f${f.id}`, id: f.id, name: f.name, kind: fKind(f), botId: f.botId, at: f.at, projectId: null, f });
  function shelf() {
    const q = lib.q.trim().toLowerCase();
    const ok = (it) => (!lib.bot || it.botId === lib.bot) && (lib.kind === "all" || it.kind === lib.kind) && (!q || it.name.toLowerCase().includes(q)) && (!lib.project || it.projectId === lib.project);
    const res = results().map(asResult), count = (st) => res.filter((x) => x.state === st).length;
    const narrowed = res.filter(ok);
    const wait = waiting().map(asResult).filter(ok); // oldest first, the same list as the review's queue
    const byNew = (x, y) => y.at - x.at;
    const counts = { review: count("review"), approved: count("approved"), rejected: count("rejected") };
    let row = [], every = [];
    if (lib.state === "review") every = wait;
    else if (lib.state === "approved") every = narrowed.filter((x) => x.state === "approved").sort(byNew);
    else if (lib.state === "rejected") every = narrowed.filter((x) => x.state === "rejected").sort(byNew);
    else { row = wait; every = [...(lib.files || []).map(asPlain).filter(ok), ...narrowed.filter((x) => x.state !== "rejected" && x.state !== "review")].sort(byNew); }
    return { row, every, counts, hasAny: (lib.files || []).length + res.length > 0 };
  }

  function row(f) {
    const b = MB.bot(f.botId);
    if (lib.confirm === f.id) {
      return `<div class="mb-row mbf-lib-row mbf-confirm" data-file="${f.id}" role="alertdialog" aria-label="Delete ${esc(f.name)}?">
        <div class="grow"><span class="mbf-confirm-q">Delete ${esc(f.name)}?</span><div class="mb-sub">It goes to the Trash for 30 days. You can undo it.</div></div>
        <div class="mbf-confirm-btns"><button class="mb-btn mbf-danger" data-del-yes="${f.id}">Delete</button><button class="mb-btn" data-del-no>Cancel</button></div></div>`;
    }
    const thumb = f.kind === "image" && f.inline ? `<span class="mbf-thumb sm"><img src="${url(f)}" alt="" loading="lazy"></span>` : `<span class="mbf-ico">${icon(fKind(f), 18)}</span>`;
    const open = openAttrs(f);
    const view = f.inline || pvKind(f.name) ? `<a class="icon-btn" href="${url(f)}" ${openAttrs(f)} title="Open" aria-label="Open ${esc(f.name)}">${SI.open}</a>` : "";
    return `<div class="mb-row mbf-lib-row" data-file="${f.id}">
      ${thumb}
      <div class="grow"><a class="mbf-name" translate="no" href="${url(f)}" ${open}>${esc(f.name)}</a>
        <div class="mb-sub"><span>${esc(b?.name || "Deleted Bot")}</span> · <span>${esc(size(f.size))}</span> · <span>${f.source === "user" ? "You sent it" : "Shared by the Bot"}</span> · <span>${esc(MB.when(f.at))}</span></div></div>
      <div class="mb-hover-acts mbf-actions">${view}<a class="icon-btn" href="${url(f)}" download="${esc(f.name)}" title="Download" aria-label="Download ${esc(f.name)}">${SI.down}</a>
      ${b ? `<button class="icon-btn" data-open-chat="${esc(f.botId)}"${aboutF(f)} title="Go to the chat" aria-label="Go to the chat with ${esc(b.name)}">${SI.chat}</button>` : ""}
      <button class="icon-btn" data-del="${f.id}" title="Delete" aria-label="Delete ${esc(f.name)}">${SI.trash}</button></div></div>`;
  }

  const mark = (state) => state === "review" ? `<span class="mbf-state review" role="img" aria-label="To review" title="To review"></span>`
    : state === "approved" ? `<span class="mbf-state approved" role="img" aria-label="Approved" title="Approved">${SI.check}</span>`
    : state === "changes" ? `<span class="mbf-state changes" role="img" aria-label="Changes asked" title="Changes asked">${SI.back}</span>`
    : state === "rejected" ? `<span class="mbf-state rejected" role="img" aria-label="Rejected" title="Rejected">&times;</span>` : "";
  const confirmBox = (it, kind) => `<div class="${kind === "tile" ? "mbf-tile" : "mb-row mbf-lib-row"} mbf-confirm" data-result="${it.id}" role="alertdialog" aria-label="Delete ${esc(it.name)}?">
        <div class="grow"><span class="mbf-confirm-q">Delete ${esc(it.name)}?</span><div class="mb-sub">It goes to the Trash for 30 days. You can undo it. The Bot is not told.</div></div>
        <div class="mbf-confirm-btns"><button class="mb-btn mbf-danger" data-rdel-yes="${it.id}">Delete</button><button class="mb-btn" data-del-no>Cancel</button></div></div>`;

  function resRow(it) {
    const r = it.r, b = MB.bot(r.botId);
    if (lib.confirm === it.key) return confirmBox(it, "row");
    return `<div class="mb-row mbf-lib-row mbf-result" data-result="${r.id}" data-rstate="${esc(r.state)}">
      <span class="mbf-ico mbf-rico">${icon(it.kind, 18)}${mark(r.state)}</span>
      <div class="grow"><button class="mbf-name" translate="no" data-review="${r.id}">${esc(r.title)}</button>
        <div class="mb-sub">${esc(KIND_WORD[it.kind] || "File")} · ${esc(b?.name || "Deleted Bot")} · ${esc(STATE_WORD[r.state] || "")}${r.versions > 1 ? ` · v${r.version}` : ""} · ${esc(MB.when(r.updatedAt))}</div></div>
      <div class="mb-hover-acts mbf-actions">${r.state === "rejected" ? `<button class="mb-btn sm" data-rrestore="${r.id}">Restore</button>` : ""}<a class="icon-btn" href="${rUrl(r)}?raw=1" download title="Download" aria-label="Download ${esc(r.title)}">${SI.down}</a>
      ${b ? `<button class="icon-btn" data-open-chat="${esc(r.botId)}"${aboutR(r)} title="Go to the chat" aria-label="Go to the chat with ${esc(b.name)}">${SI.chat}</button>` : ""}
      <button class="icon-btn" data-rdel="${r.id}" title="Delete" aria-label="Delete ${esc(r.title)}">${SI.trash}</button></div></div>`;
  }

  const ext = (name) => (name.includes(".") ? name.split(".").pop().toLowerCase() : "");
  const isText = (f) => /^(txt|md|csv|tsv|json|log)$/.test(ext(f.name)) && (f.mime || "").startsWith("text/") || f.mime === "application/json";
  const day = (ms) => { // the owner's clock (Settings zone), like every time on the page
    const diff = MB.zone.daysAgo(ms);
    return diff === 0 ? "Today" : diff === 1 ? "Yesterday" : MB.zone.fmt({ month: "short", day: "numeric" }, ms);
  };
  // Date buckets for the Library: whole days in the owner's zone, rolling (the last 7 days, the last 30 days).
  const bucket = (ms) => { const d = MB.zone.daysAgo(ms); return d <= 0 ? "Today" : d === 1 ? "Yesterday" : d < 7 ? "Last 7 days" : d < 30 ? "This month" : "Older"; };
  // Who made it and when it was added are detail: two plain first rows of the card's "..." menu (list view keeps them as columns).
  const facts = (b, at) => `<div class="mm-row" role="presentation"><span>Made by</span><span class="mm-v">${esc(b?.name || "Deleted Bot")}</span></div><div class="mm-row" role="presentation"><span>Added</span><span class="mm-v">${esc(day(at))}</span></div>`;
  // What a text file shows: its first lines, plainly (Markdown marks trimmed).
  const peek = (t) => t.split("\n").slice(0, 9).map((l) => l.replace(/^\s{0,3}(#{1,6}|[-*>])\s+/, "").replace(/\*\*|__/g, "").slice(0, 60)).join("\n").trim();

  function preview(f) {
    if (f.kind === "image" && f.inline) return `<img src="${url(f)}" alt="" loading="lazy" decoding="async">`;
    if (isText(f)) {
      const h = lib.heads[f.id];
      return `<pre class="mbf-peek" data-head="${f.id}">${h ? esc(peek(h)) : ""}</pre>`;
    }
    if (fKind(f) === "video") return videoCover(url(f), ext(f.name));
    if (fKind(f) === "audio") return audioCover(ext(f.name));
    return `<span class="mbf-mark"><b>${esc((ext(f.name) || "file").slice(0, 5).toUpperCase())}</b></span>`;
  }
  // A video tile shows a frame of the video itself (the browser draws it from the first bytes) with a quiet play mark.
  // The file is only asked for when its tile comes into view; if the browser cannot draw it, the tile falls back to the type word.
  const videoCover = (src, e) => `<span class="mbf-cover"><video class="mbf-vid" muted playsinline preload="none" data-src="${esc(src)}" aria-hidden="true" tabindex="-1"></video><span class="mbf-mark mbf-fallback"><b>${esc((e || "video").slice(0, 5).toUpperCase())}</b></span><span class="mbf-play" aria-hidden="true">${SI.play}</span></span>`;
  const audioCover = (e) => `<span class="mbf-mark mbf-audio">${icon("audio", 34)}<b>${esc((e || "audio").slice(0, 5).toUpperCase())}</b></span>`;

  function resPreview(r, kind) {
    // Slides show their first slide: the picture the Bot published with --preview (the guide asks for it).
    if (kind === "slides" && r.thumb) return `<img src="${esc(r.thumb)}" alt="" loading="lazy" decoding="async">`;
    if (kind === "image") return `<img src="${rUrl(r)}?raw=1" alt="" loading="lazy" decoding="async">`;
    if (/^(md|txt|csv|tsv|json|log)$/.test(r.format)) {
      const key = `r${r.id}/${r.version}`, h = lib.heads[key];
      return `<pre class="mbf-peek" data-head="${key}" data-src="${rUrl(r)}?raw=1">${h ? esc(peek(h)) : ""}</pre>`;
    }
    return `<span class="mbf-mark"><b>${esc((r.format || "file").slice(0, 5).toUpperCase())}</b></span>`;
  }
  function resTile(it) {
    const r = it.r, b = MB.bot(r.botId);
    if (lib.confirm === it.key) return confirmBox(it, "tile");
    const menu = lib.menu === it.key ? `<div class="mbf-menu" role="menu" aria-label="Actions for ${esc(r.title)}">
        ${facts(b, r.updatedAt)}
        <button role="menuitem" data-review="${r.id}">${SI.open}${r.state === "review" ? "Review" : "Open"}</button>
        <a role="menuitem" href="${rUrl(r)}?raw=1" download>${SI.down}Download</a>
        ${b ? `<button role="menuitem" data-open-chat="${esc(r.botId)}"${aboutR(r)}>${SI.chat}Go to the chat</button>` : ""}
        ${manyChats() ? `<button role="menuitem" data-about-pick${aboutR(r)}>${SI.chat}Ask in a group chat or Huddle…</button>` : ""}
        <button role="menuitem" class="danger" data-rdel="${r.id}">${SI.trash}Delete</button></div>` : "";
    return `<div class="mbf-tile mbf-result ${r.state === "review" ? "waits" : ""} ${lib.menu === it.key ? "menu-open" : ""}" data-result="${r.id}" data-rstate="${esc(r.state)}">
      <button class="mbf-pv-tile k-${esc(it.kind)}" data-review="${r.id}" tabindex="-1" aria-hidden="true">${resPreview(r, it.kind)}</button>${mark(r.state)}
      <button class="mbf-more" data-tile-menu="${it.key}" aria-haspopup="menu" aria-expanded="${lib.menu === it.key}" title="Actions" aria-label="Actions">${SI.more}</button>${menu}
      <button class="mbf-name mbf-tile-name" translate="no" data-review="${r.id}" title="${esc(r.title)}">${esc(r.title)}</button>
      <div class="mbf-tile-meta"><span class="mbf-type">${esc(KIND_WORD[it.kind] || "File")}</span>${r.state === "rejected" ? `<button class="mb-btn sm mbf-restore" data-rrestore="${r.id}">Restore</button>` : STATE_WORD[r.state] ? `<span class="mbf-day">${STATE_WORD[r.state]}</span>` : ""}</div></div>`;
  }
  // A tile's actions open in the shared menu (a small list on a laptop, a sheet on a phone). The tile draws its own list of
  // actions as before; it is read once, then each choice clicks a copy of its button inside the page, so the page's handlers run.
  function tileMenu(el, tm) {
    const id = /^r/.test(tm.dataset.tileMenu) ? tm.dataset.tileMenu : +tm.dataset.tileMenu;
    lib.menu = id; paint(); lib.menu = null;
    const box = el.querySelector(".mbf-menu"), btn = el.querySelector(`[data-tile-menu="${tm.dataset.tileMenu}"]`);
    if (!box || !btn) return;
    const title = box.getAttribute("aria-label") || "Actions";
    const items = [];
    box.querySelectorAll(".mm-row, [role=menuitem]").forEach((n) => {
      if (n.matches(".mm-row")) return void items.push({ label: n.firstElementChild?.textContent || "", value: n.lastElementChild?.textContent || "", info: true });
      const label = n.textContent.trim(), danger = n.classList.contains("danger");
      if (danger && items.length) items.push("-");
      if (n.tagName === "A") return void items.push({ label, icon: n.hasAttribute("download") ? "dl" : "ext", href: n.getAttribute("href"), attrs: n.hasAttribute("download") ? `download="${MB.esc(n.getAttribute("download") || "")}"` : "" });
      const copy = n.cloneNode(true); copy.hidden = true;
      items.push({ label, danger, icon: danger ? "trash" : n.dataset.openChat || n.hasAttribute("data-about-pick") ? "chat" : "eye", onClick: () => { el.append(copy); copy.click(); copy.remove(); } });
    });
    box.remove();
    btn.closest(".menu-open")?.classList.remove("menu-open");
    MB.menu(btn, items, { title: title.replace(/^Actions for /, ""), label: title });
  }
  const entry = (it) => (it.result ? (lib.layout === "list" ? resRow(it) : resTile(it)) : (lib.layout === "list" ? row(it.f) : tile(it.f)));

  function tile(f) {
    const b = MB.bot(f.botId);
    if (lib.confirm === f.id) {
      return `<div class="mbf-tile mbf-confirm" data-file="${f.id}" role="alertdialog" aria-label="Delete ${esc(f.name)}?">
        <span class="mbf-confirm-q">Delete ${esc(f.name)}?</span><div class="mb-sub">It goes to the Trash for 30 days. You can undo it.</div>
        <div class="mbf-confirm-btns"><button class="mb-btn mbf-danger" data-del-yes="${f.id}">Delete</button><button class="mb-btn" data-del-no>Cancel</button></div></div>`;
    }
    const open = openAttrs(f);
    const menu = lib.menu === f.id ? `<div class="mbf-menu" role="menu" aria-label="Actions for ${esc(f.name)}">
        ${facts(b, f.at)}
        ${f.inline || pvKind(f.name) ? `<button role="menuitem" data-view="${f.id}">${SI.open}Open</button>` : ""}
        <a role="menuitem" href="${url(f)}" download="${esc(f.name)}">${SI.down}Download</a>
        ${b ? `<button role="menuitem" data-open-chat="${esc(f.botId)}"${aboutF(f)}>${SI.chat}Go to the chat</button>` : ""}
        ${manyChats() ? `<button role="menuitem" data-about-pick${aboutF(f)}>${SI.chat}Ask in a group chat or Huddle…</button>` : ""}
        <button role="menuitem" class="danger" data-del="${f.id}">${SI.trash}Delete</button></div>` : "";
    return `<div class="mbf-tile ${lib.menu === f.id ? "menu-open" : ""}" data-file="${f.id}">
      <a class="mbf-pv-tile k-${esc(fKind(f))}" href="${url(f)}" ${open} tabindex="-1" aria-hidden="true">${preview(f)}</a>
      <button class="mbf-more" data-tile-menu="${f.id}" aria-haspopup="menu" aria-expanded="${lib.menu === f.id}" title="Actions" aria-label="Actions">${SI.more}</button>${menu}
      <a class="mbf-name mbf-tile-name" translate="no" href="${url(f)}" ${open} title="${esc(f.name)}">${esc(f.name)}</a>
      <div class="mbf-tile-meta"><span class="mbf-type">${esc(KIND_WORD[fKind(f)] || "File")}</span></div></div>`;
  }

  // Fetch the first lines of text files when their tile scrolls into view.
  let headObs = null;
  function watchHeads(el) {
    const todo = [...el.querySelectorAll("pre[data-head]")].filter((p) => !p.textContent && lib.heads[p.dataset.head] === undefined);
    if (!todo.length) return;
    const load = async (p) => {
      const id = p.dataset.head;
      if (lib.heads[id] !== undefined) return;
      lib.heads[id] = "";
      try {
        const r = await fetch(p.dataset.src || `/api/files/${id}?head=1`);
        if (r.ok) lib.heads[id] = (await r.text()).slice(0, 2000);
      } catch {}
      // The page may have been redrawn while this loaded: fill whichever previews are on screen now.
      if (lib.heads[id]) (lib.el || document).querySelectorAll(`pre[data-head="${id}"]`).forEach((x) => { x.textContent = peek(lib.heads[id]); });
    };
    if (!("IntersectionObserver" in window)) return void todo.forEach(load);
    headObs?.disconnect();
    headObs = new IntersectionObserver((entries) => entries.forEach((en) => { if (en.isIntersecting) { headObs.unobserve(en.target); load(en.target); } }), { rootMargin: "200px" });
    todo.forEach((p) => headObs.observe(p));
  }

  // On a phone the three filters live in one sheet behind the Filters button; the bar keeps search, the state tabs and the layout switch.
  function filterSheet() {
    const bots = MB.bots().filter((b) => !b.hidden);
    const sel = (id, label, opts, cur) => `<label class="k-fl"><span>${label}</span><select id="${id}" class="k-field">${opts.map(([v, t]) => `<option value="${esc(v)}" ${cur === v ? "selected" : ""}>${esc(t)}</option>`).join("")}</select></label>`;
    MB.dialog({
      title: "Filters",
      body: `<div class="mbf-fsheet">${sel("mbf-f-kind", "Type", KINDS.map(([k, t]) => [k, k === "all" ? "All types" : t]), lib.kind)}
        ${sel("mbf-f-bot", "Made by", [["", "All Bots"], ...bots.map((b) => [b.id, b.name])], lib.bot)}
        ${lib.projects.length ? sel("mbf-f-project", "Sprint", [["", "All sprints"], ...lib.projects.map((r) => [r.id, r.name])], lib.project) : ""}</div>`,
      actions: [
        { label: "Clear", onClick: () => { lib.kind = "all"; lib.bot = ""; lib.project = ""; paint(); } },
        { label: "Show files", kind: "primary", onClick: (d) => { lib.kind = d.querySelector("#mbf-f-kind").value; lib.bot = d.querySelector("#mbf-f-bot").value; lib.project = d.querySelector("#mbf-f-project")?.value || ""; paint(); } },
      ],
    });
  }

  // Draw a frame for each video tile when it scrolls into view. #t=0.1 asks for the first moment instead of a black start.
  let coverObs = null;
  function watchCovers(el) {
    const todo = [...el.querySelectorAll("video.mbf-vid[data-src]")];
    if (!todo.length) return;
    const fail = (v) => v.closest(".mbf-cover")?.classList.add("failed");
    const start = (v) => {
      if (!v.dataset.src) return;
      v.addEventListener("error", () => fail(v), { once: true });
      v.preload = "metadata";
      const ready = () => v.closest(".mbf-cover")?.classList.add("ready");
      v.addEventListener("loadeddata", ready, { once: true }); v.addEventListener("loadedmetadata", () => { if (v.videoWidth) ready(); }, { once: true });
      v.src = `${v.dataset.src}#t=0.1`; v.removeAttribute("data-src"); v.load();
    };
    coverObs?.disconnect();
    if (!("IntersectionObserver" in window)) return void todo.forEach(start);
    coverObs = new IntersectionObserver((entries) => entries.forEach((en) => { if (en.isIntersecting) { coverObs.unobserve(en.target); start(en.target); } }), { rootMargin: "200px" });
    todo.forEach((v) => coverObs.observe(v));
  }

  function empty(title, sentence, button = "") {
    const b = MB.bots().find((x) => x.primary && !x.hidden) || MB.bots().find((x) => !x.hidden);
    return `<div class="mb-empty">${b ? `<span class="bob">${MB.avatar(b.color, b.shape, 72)}</span>` : ""}<div class="t">${esc(title)}</div><div class="s">${esc(sentence)}</div>${button}</div>`;
  }

  const MAX_ROW = 6;
  function paint() {
    const el = lib.el;
    if (!el || !el.isConnected || MB.state.view !== "library") return; // the page body is shared: draw only while the Library is on screen
    if (lib.view === "trash") { el._painted = ""; el.innerHTML = trashView(); return; }
    const bots = MB.bots().filter((b) => !b.hidden);
    const focusId = ["mbf-q", "mbf-kind", "mbf-bot", "mbf-project"].find((i) => document.activeElement?.id === i) || "";
    const focused = focusId === "mbf-q";
    const caret = focused ? document.activeElement.selectionStart : 0;
    const first = MB.bots().find((b) => b.primary)?.id || bots[0]?.id || "";
    const sh = shelf();
    if (lib.state === "rejected" && !sh.counts.rejected) lib.state = "all";
    lib.qIds = sh.row.length ? sh.row.map((x) => x.id) : lib.state === "review" ? sh.every.map((x) => x.id) : [];
    const one = (items) => (lib.layout === "list" ? `<div class="d-card mbf-list">${items.map(entry).join("")}</div>` : `<div class="mbf-grid">${items.map(entry).join("")}</div>`);
    // Newest-first lists sit under Today, Yesterday, Last 7 days, This month and Older (the owner's clock). The waiting queue keeps its own order.
    const grid = (items) => {
      if (lib.state === "review") return one(items);
      const groups = [];
      for (const it of items) { const name = bucket(it.at); const g = groups[groups.length - 1]; if (g && g.name === name) g.items.push(it); else groups.push({ name, items: [it] }); }
      return groups.map((g) => `<h2 class="mb-section-title mbf-bucket" data-bucket="${g.name}">${esc(t({ "Today": "bToday", "Yesterday": "bYesterday", "Last 7 days": "bWeek", "This month": "bMonth", "Older": "bOlder" }[g.name]))}</h2>${one(g.items)}`).join("");
    };
    let body = "";
    // While the files load: grey cards in the shape of the page, so nothing jumps when the real ones arrive.
    if (lib.files === null) body = lib.layout === "list"
      ? `<div class="d-card mbf-list mbf-ghosts" role="status" aria-label="Loading files">${`<div class="mbf-ghost row" aria-hidden="true"><span class="gh-l"></span><span class="gh-l s"></span></div>`.repeat(6)}</div>`
      : `<div class="mbf-grid mbf-ghosts" role="status" aria-label="Loading files">${`<div class="mbf-tile mbf-ghost" aria-hidden="true"><span class="mbf-pv-tile"></span><span class="gh-l"></span><span class="gh-l s"></span></div>`.repeat(6)}</div>`;
    else if (!sh.hasAny) body = empty("No files yet", "Attach one in a chat with the paperclip, or ask a Bot to make one.", first ? `<button class="mb-btn primary" data-open-chat="${esc(first)}">Open a chat</button>` : "");
    else {
      if (sh.row.length) {
        const shown = sh.row.slice(0, MAX_ROW);
        body += `<section class="mbf-review" aria-label="To review"><div class="mbf-rhead"><h2 class="mbf-rtitle" data-fk="toreview">To review · ${sh.row.length}</h2>
          ${sh.row.length > shown.length ? `<button class="mbf-rmore" data-state="review">See all ${sh.row.length}</button>` : ""}</div>
          <div class="mbf-rgrid ${lib.layout === "list" ? "as-list" : ""}">${shown.map(lib.layout === "list" ? resRow : resTile).join("")}</div></section>`;
      }
      if (sh.every.length) body += `${sh.row.length ? `<div class="mb-section-title">Everything</div>` : ""}${grid(sh.every)}`;
      else if (!sh.row.length) body += lib.state === "review" ? empty("Nothing is waiting for you", "When a Bot hands in a file for your OK, it shows here.")
        : lib.state === "approved" ? empty("Nothing approved yet", "Files you approve show here.") : empty("No files match", "Try another word or clear the filters.", `<button class="mb-btn" data-clear>Clear filters</button>`);
    }
    const nFilters = (lib.kind !== "all" ? 1 : 0) + (lib.bot ? 1 : 0) + (lib.project ? 1 : 0);
    const STATES = [["review", "To review", sh.counts.review], ["approved", "Approved", 0], ["all", "All", 0], ...(sh.counts.rejected ? [["rejected", "Rejected", 0]] : [])];
    const html = `<div class="mbf-lib ${lib.layout}">${lib.error ? `<div class="mbf-error">Couldn't load the latest files. ${esc(lib.error)}</div>` : ""}
      ${MB.spaces ? MB.spaces.libTabs("files") : ""}
      <div class="mb-toolbar mbf-toolbar">
        <label class="mb-search mbf-search">${SI.search}<input id="mbf-q" type="search" placeholder="Search" value="${esc(lib.q)}" aria-label="Search files by name"></label>
        <div class="mb-seg mbf-states" role="group" aria-label="Show">${STATES.map(([k, t, n]) => `<button data-state="${k}" aria-pressed="${lib.state === k}" class="${lib.state === k ? "on" : ""} ${k === "review" && n ? "waits" : ""}">${t}${n ? ` <span class="n">${n}</span>` : ""}</button>`).join("")}</div>
        <div class="mbf-filters" role="group" aria-label="Filters">
          <select id="mbf-kind" class="mb-input mbf-sel ${lib.kind !== "all" ? "set" : ""}" aria-label="Filter by type">${KINDS.map(([k, t]) => `<option value="${k}" ${lib.kind === k ? "selected" : ""}>${k === "all" ? "All types" : t}</option>`).join("")}</select>
          <select id="mbf-bot" class="mb-input mbf-sel ${lib.bot ? "set" : ""}" aria-label="Filter by Bot"><option value="">All Bots</option>${bots.map((b) => `<option value="${esc(b.id)}" ${lib.bot === b.id ? "selected" : ""}>${esc(b.name)}</option>`).join("")}</select>
          ${lib.projects.length ? `<select id="mbf-project" class="mb-input mbf-sel ${lib.project ? "set" : ""}" aria-label="Filter by sprint"><option value="">All sprints</option>${lib.projects.map((r) => `<option translate="no" value="${esc(r.id)}" ${lib.project === r.id ? "selected" : ""}>${esc(r.name)}</option>`).join("")}</select>` : ""}
          ${nFilters ? `<button class="mb-btn mbf-clear" data-clear-filters title="Clear filters">Clear</button>` : ""}
        </div>
        <button class="mb-btn mbf-filter-btn ${nFilters ? "set" : ""}" data-filters aria-haspopup="dialog" aria-label="Filters${nFilters ? `, ${nFilters} on` : ""}">${SI.filter}<span>Filters</span>${nFilters ? `<span class="n">${nFilters}</span>` : ""}</button>
        ${MB.makeNew?.hidden ? "" : `<button type="button" class="mb-btn mbf-newdoc" data-new-doc>${(MB.makeNew?.tiles.length || 1) > 1 ? "New" : "New doc"}</button>`}
        <div class="mb-seg mbf-layout" role="group" aria-label="Show files as">${[["grid", "Grid"], ["list", "List"]].map(([k, t]) => `<button data-layout="${k}" aria-pressed="${lib.layout === k}" class="${lib.layout === k ? "on" : ""}" title="${t}" aria-label="${t}">${SI[k]}</button>`).join("")}</div>
      </div>
      ${body}
      <div class="mbf-foot"><button class="mbf-trash-link" data-open-notes-page><span>Notes your Bots keep</span></button><button class="mbf-trash-link" data-trash>${SI.trash}<span>Trash${lib.trashCount ? ` (${lib.trashCount})` : ""}</span></button></div></div>`;
    // The page draws once per change: the same picture is not drawn again (a redraw replays the tiles' pop-in, which looked like a flicker).
    if (el._painted === html) return;
    el._painted = html;
    el.innerHTML = html;
    watchHeads(el);
    watchCovers(el);
    if (focused) { const q = el.querySelector("#mbf-q"); q.focus(); q.setSelectionRange(caret, caret); }
    else if (focusId) el.querySelector(`#${focusId}`)?.focus();
  }

  // Several things arrive close together when the Library opens (the review list, the files, the trash): draw once for all of them.
  let soon = 0;
  const paintSoon = () => { clearTimeout(soon); soon = setTimeout(paint, 80); };
  MB.on("reviewList", () => { if (MB.state.view === "library") { if (lib.view === "trash") loadTrash().then(paint); else paintSoon(); } });

  MB.view({
    id: "library",
    title: "Library",
    order: 40,
    group: "main",
    icon: `<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>`,
    render(el) {
      lib.el = el;
      lib.view = "files"; lib.confirm = null; lib.menu = null; lib.layout = readLayout();
      if (!lib.docBound) {
        lib.docBound = true;
      }
      el.onclick = (e) => {
        if (e.target.closest("[data-libtab=spaces]")) return void MB.openView("spaces");
        if (e.target.closest("[data-libtab]")) return;
        const lay = e.target.closest("[data-layout]");
        if (lay) { lib.layout = lay.dataset.layout; lib.menu = null; try { localStorage.setItem(LAYOUT_KEY, lib.layout); } catch {} return paint(); }
        const tm = e.target.closest("[data-tile-menu]");
        if (tm) return void tileMenu(el, tm);
        const vw = e.target.closest("[data-view]");
        if (vw) { lib.menu = null; const f = (lib.files || []).find((x) => x.id === +vw.dataset.view); if (f) MB.files.openViewer(url(f), f.name, null, null); return; }
        const rv1 = e.target.closest("[data-review]");
        if (rv1) { lib.menu = null; return void openResult(+rv1.dataset.review); }
        const st1 = e.target.closest("[data-state]");
        if (st1 && !st1.closest(".mbf-result")) { lib.state = st1.dataset.state; lib.menu = null; return paint(); }
        const rr = e.target.closest("[data-rrestore]");
        if (rr) return void restoreResult(+rr.dataset.rrestore);
        const rd = e.target.closest("[data-rdel]");
        if (rd && lib.layout === "grid") { const id = +rd.dataset.rdel, nm = results().find((x) => x.id === id)?.title || ""; lib.menu = null; paint(); return void gridConfirm(nm, () => deleteResult(id)); }
        if (rd) { lib.confirm = `r${rd.dataset.rdel}`; lib.menu = null; return paint(); }
        const rdy = e.target.closest("[data-rdel-yes]");
        if (rdy) return void deleteResult(+rdy.dataset.rdelYes);
        if (e.target.closest(".mbf-menu a")) return void setTimeout(() => { lib.menu = null; paint(); }, 0);
        const dl = e.target.closest("[data-del]");
        if (dl && lib.layout === "grid") { const id = +dl.dataset.del, nm = (lib.files || []).find((x) => x.id === id)?.name || ""; lib.menu = null; paint(); return void gridConfirm(nm, () => deleteFile(id)); }
        if (dl) { lib.confirm = +dl.dataset.del; lib.menu = null; return paint(); }
        const dy = e.target.closest("[data-del-yes]");
        if (dy) return void deleteFile(+dy.dataset.delYes);
        if (e.target.closest("[data-del-no]")) { lib.confirm = null; return paint(); }
        if (e.target.closest("[data-open-notes-page]")) { if (MB.notes) MB.notes.backTo = null; return void MB.openView("notes"); }
        if (e.target.closest("[data-trash]")) { lib.view = "trash"; lib.confirm = null; paint(); loadTrash().then(paint); return; }
        if (e.target.closest("[data-back-lib]")) { lib.view = "files"; return paint(); }
        const rs = e.target.closest("[data-restore]");
        if (rs) { const [k, id] = rs.dataset.restore.split(":"); return void restoreTrash(k, +id); }
        if (lib.confirm !== null && e.target.closest(".mbf-confirm")) return;
        const k = e.target.closest("[data-kind]");
        if (k) { lib.kind = k.dataset.kind; return paint(); }
        if (e.target.closest("[data-new-doc]")) { const tl = MB.makeNew?.tiles || []; return void (tl.length > 1 ? MB.makeNew.open(e.target.closest("[data-new-doc]")) : (tl[0] ? tl[0].create() : MB.newDoc?.())); }
        if (e.target.closest("[data-filters]")) return void filterSheet();
        if (e.target.closest("[data-clear-filters]")) { lib.kind = "all"; lib.bot = ""; lib.project = ""; return paint(); }
        if (e.target.closest("[data-clear]")) { lib.bot = ""; lib.kind = "all"; lib.q = ""; lib.project = ""; lib.state = "all"; return paint(); }
        const ap = e.target.closest("[data-about-pick]");
        if (ap) { lib.menu = null; return void pickChat(ap); }
        const o = e.target.closest("[data-open-chat]");
        if (o && o.dataset.openChat) lib.menu = null;
        if (o && o.dataset.openChat) return void goToChat(o);
        // A click anywhere on a file row opens (or downloads) the file.
        const r = e.target.closest(".mbf-lib-row");
        if (r && !r.matches(".mbf-trash-row, .mbf-confirm") && !e.target.closest("a, button")) r.querySelector(".mbf-name")?.click();
      };
      el.oninput = (e) => { if (e.target.id === "mbf-q") { lib.q = e.target.value; paint(); } };
      el.onchange = (e) => { if (e.target.id === "mbf-kind") { lib.kind = e.target.value; paint(); } if (e.target.id === "mbf-bot") { lib.bot = e.target.value; paint(); } if (e.target.id === "mbf-project") { lib.project = e.target.value; paint(); } };
      paint();
      refreshLibrary();
    },
  });
})();
