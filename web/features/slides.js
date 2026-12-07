// Feature: Slides. A deck is a Markdown file (artifact type "presentation") where slides are cut at lines of `---`.
// You and the Bot both edit it, like a Doc (the same save, history and "ask the Bot" routes), and it downloads as PowerPoint or PDF.
// - Read: slide rail on the left, the slide big on the right. Present: full screen, arrow keys or tap to move, Esc to leave.
// - Edit: change the title and the words of one slide; add, move or remove slides. Saves by itself; one Edit session is one version.
// - Ask the Bot: one box; the request goes to the deck's Bot, who rewrites the deck.
// To leave it out: remove the two lines in index.html. A deck then opens as a plain Markdown page.
(() => {
  "use strict";
  const { esc } = MB;
  const T = { present: "Present", edit: "Edit", done: "Done", add: "Add slide", remove: "Remove slide", up: "Move up", down: "Move down", saving: "Saving", saved: "Saved", notSaved: "Not saved. Trying again",
    title: "Title", words: "Words on the slide", ask: "Ask {bot}", askPh: "What should change in this deck?", send: "Send", failed: "Could not do that", slideOf: "Slide {n} of {m}", rail: "Slides", close: "Close", next: "Next", prev: "Previous",
    newTitle: "New slide", theBot: "The Bot", sent: "{bot} is on it. The deck updates when it is done.", empty: "This deck has no slides yet.", slideN: "Slide {n}", notes: "Speaker notes", notesShow: "Notes", picture: "Add picture", fromLib: "From the Library", fromComputer: "From this computer", pickPic: "Choose a picture", noPics: "No pictures in the Library yet.", removePic: "Remove picture", picFailed: "That picture could not be added.", pictureOf: "Picture {n}" };
  const fill = (s, o) => MB.t(s).replace(/\{(\w+)\}/g, (_, k) => o[k]);
  const $ = (id) => document.getElementById(id);

  // ---- The deck as text: slides cut at `---` lines (never inside a code fence) ----
  function split(text) {
    const slides = []; let cur = [], fence = false;
    for (const line of String(text).replace(/\r\n?/g, "\n").split("\n")) {
      if (/^\s*```/.test(line)) fence = !fence;
      if (!fence && line.trim() === "---") { slides.push(cur.join("\n")); cur = []; } else cur.push(line);
    }
    slides.push(cur.join("\n"));
    const out = slides.map((s) => s.replace(/^\n+|\n+$/g, "")).filter((s, i, a) => s.trim() || a.length === 1);
    return out.map(parse);
  }
  const OK_SRC = /^\/api\/(files\/\d+|artifacts\/\d+\/img\/[A-Za-z0-9]+\.(png|jpg|gif|webp))$/;
  const IMG = /^!\[([^\]]*)\]\(([^)\s]+)\)\s*$/;
  function parse(src) { // title = the first "# " line; pictures = lines that are only a picture; notes = a "::: notes" block; the rest is the words
    let lines = src.split("\n"), notes = "";
    const n0 = lines.findIndex((l) => /^:::\s*notes\s*$/.test(l.trim()));
    if (n0 >= 0) { let n1 = lines.findIndex((l, i) => i > n0 && l.trim() === ":::"); if (n1 < 0) n1 = lines.length; notes = lines.slice(n0 + 1, n1).join("\n").trim(); lines = [...lines.slice(0, n0), ...lines.slice(n1 + 1)]; }
    const pics = [], rest = [];
    for (const l of lines) { const m = IMG.exec(l.trim()); if (m) { if (OK_SRC.test(m[2])) pics.push({ alt: m[1], url: m[2] }); /* a picture from anywhere else cannot be shown or exported, so it is left out */ } else rest.push(l); }
    const i = rest.findIndex((l) => l.trim());
    if (i >= 0 && /^#{1,2}\s/.test(rest[i])) return { title: rest[i].replace(/^#{1,2}\s+/, "").trim(), body: rest.slice(i + 1).join("\n").replace(/^\n+|\n+$/g, ""), pics, notes };
    return { title: "", body: rest.join("\n").trim(), pics, notes };
  }
  const one = (s) => [s.title ? `# ${s.title}` : "", s.body, ...(s.pics || []).map((p) => `![${String(p.alt || "").replace(/[\[\]\n]/g, " ")}](${p.url})`), s.notes ? `::: notes\n${s.notes.replace(/^:::/gm, " :::")}\n:::` : ""].filter((x) => x && x.trim()).join("\n\n");
  const join = (slides) => slides.map(one).join("\n\n---\n\n") + "\n";

  // ---- Drawing one slide ----
  const slideHtml = (s, i) => {
    const lead = i === 0 && s.title && !s.body.trim() && !(s.pics || []).length;
    const pics = (s.pics || []).length ? `<div class="sl-pics">${s.pics.map((p, k) => `<img src="${esc(p.url)}" alt="${esc(p.alt || fill(T.pictureOf, { n: k + 1 }))}">`).join("")}</div>` : "";
    return `<div class="sl-slide${lead ? " lead" : ""}${pics ? " haspics" : ""}">${s.title ? `<h2>${esc(s.title)}</h2>` : ""}<div class="sl-cols"><div class="sl-body">${s.body.trim() ? MB.md(s.body) : ""}</div>${pics}</div></div>`;
  };

  let st = null; // { id, version, botId, slides, at, key, editing, save: { timer, busy, dirty, session } }
  const botName = () => MB.bot?.(st?.botId)?.name || MB.t(T.theBot);

  function paint() {
    const root = $("rv-doc"); if (!root || !st) return;
    const n = st.slides.length;
    if (st.at >= n) st.at = Math.max(0, n - 1);
    const s = st.slides[st.at] || { title: "", body: "" };
    root.innerHTML = `<div class="sl-tools" role="toolbar">
        <button type="button" class="k-btn primary" data-sl="present"${n ? "" : " disabled"}>${esc(MB.t(T.present))}</button>
        <button type="button" class="k-btn" data-sl="edit" aria-pressed="${st.editing}">${esc(MB.t(st.editing ? T.done : T.edit))}</button>
        ${st.editing ? `<button type="button" class="k-btn" data-sl="add">${esc(MB.t(T.add))}</button>` : ""}
        <span class="sl-st" id="sl-st" role="status"></span>
        <span class="sl-count">${esc(fill(T.slideOf, { n: n ? st.at + 1 : 0, m: n }))}</span></div>
      <div class="sl-wrap">
        <ol class="sl-rail" aria-label="${esc(MB.t(T.rail))}">${st.slides.map((x, i) => `<li><button type="button" class="sl-thumb${i === st.at ? " on" : ""}" data-sl="go" data-i="${i}" aria-label="${esc(fill(T.slideN, { n: i + 1 }))}${x.title ? ": " + esc(x.title) : ""}"${i === st.at ? ' aria-current="true"' : ""}><span class="sl-no">${i + 1}</span><span class="sl-mini">${slideHtml(x, i)}</span></button></li>`).join("")}</ol>
        <div class="sl-main">${n ? `<div class="sl-stage">${slideHtml(s, st.at)}</div>${!st.editing && s.notes ? `<p class="sl-notes"><b>${esc(MB.t(T.notes))}</b> ${esc(s.notes)}</p>` : ""}` : `<p class="mb-sub">${esc(MB.t(T.empty))}</p>`}
          ${st.editing && n ? `<div class="sl-form"><label class="mb-field">${esc(MB.t(T.title))}<input id="sl-title" type="text" value="${esc(s.title)}" autocomplete="off"></label>
            <label class="mb-field">${esc(MB.t(T.words))}<textarea id="sl-words" rows="7">${esc(s.body)}</textarea></label>
            <div class="sl-pl">${(s.pics || []).map((p, k) => `<span class="sl-pi"><img src="${esc(p.url)}" alt="${esc(fill(T.pictureOf, { n: k + 1 }))}"><button type="button" class="k-btn" data-sl="rmpic" data-k="${k}" aria-label="${esc(MB.t(T.removePic))}">×</button></span>`).join("")}<button type="button" class="k-btn" data-sl="addpic">${esc(MB.t(T.picture))}</button></div>
            <label class="mb-field">${esc(MB.t(T.notes))}<textarea id="sl-notes" rows="3">${esc(s.notes || "")}</textarea></label>
            <div class="sl-row"><button type="button" class="k-btn" data-sl="up"${st.at ? "" : " disabled"}>${esc(MB.t(T.up))}</button><button type="button" class="k-btn" data-sl="down"${st.at < n - 1 ? "" : " disabled"}>${esc(MB.t(T.down))}</button><button type="button" class="k-btn danger" data-sl="remove">${esc(MB.t(T.remove))}</button></div></div>` : ""}
        </div></div>
      <form class="sl-ask" data-sl="askform"><input id="sl-q" type="text" placeholder="${esc(MB.t(T.askPh))}" aria-label="${esc(fill(T.ask, { bot: botName() }))}" autocomplete="off"><button type="submit" class="k-btn primary">${esc(fill(T.ask, { bot: botName() }))}</button></form>`;
    $("sl-title")?.addEventListener("input", edited); $("sl-words")?.addEventListener("input", edited); $("sl-notes")?.addEventListener("input", edited);
  }
  const status = (m) => { const e = $("sl-st"); if (e) e.textContent = m ? MB.t(m) : ""; };

  // ---- Saving: the deck text goes to the same route a Doc uses; a clash is merged by the server ----
  function edited() {
    const s = st.slides[st.at]; if (!s) return;
    s.title = $("sl-title").value; s.body = $("sl-words").value; s.notes = $("sl-notes")?.value || "";
    // keep the big slide and the thumbnail in step without redrawing the fields under the cursor
    const stage = document.querySelector(".sl-stage"); if (stage) stage.innerHTML = slideHtml(s, st.at);
    const mini = document.querySelector(`.sl-thumb[data-i="${st.at}"] .sl-mini`); if (mini) mini.innerHTML = slideHtml(s, st.at);
    dirty();
  }
  function dirty() { st.dirty = true; clearTimeout(st.timer); status(T.saving); st.timer = setTimeout(save, 800); }
  async function save() {
    if (!st || !st.dirty || st.busy) return;
    st.busy = true; const sent = join(st.slides); st.dirty = false;
    try {
      const r = await MB.api("POST", `/api/artifacts/${st.id}/doc/save`, { text: sent, base: st.version, session: st.session });
      st.version = r.version; status(T.saved);
    } catch { st.dirty = true; status(T.notSaved); st.timer = setTimeout(save, 4000); }
    finally { st.busy = false; if (st?.dirty && !st.timer) st.timer = setTimeout(save, 300); }
  }
  async function flush() { clearTimeout(st?.timer); st && (st.timer = 0); if (st?.dirty) await save(); }

  async function act(what, i) {
    if (!st) return;
    const n = st.slides.length;
    if (what === "go") { st.at = +i; paint(); return; }
    if (what === "edit") { if (st.editing) { await flush(); st.editing = false; MB.review?.reload?.(); return; } st.editing = true; st.session = `s${Date.now().toString(36)}`; paint(); return; }
    if (what === "add") { st.slides.splice(st.at + 1, 0, { title: MB.t(T.newTitle), body: "" }); st.at++; paint(); dirty(); $("sl-title")?.select(); return; }
    if (what === "remove") { if (n <= 1) { st.slides[0] = { title: "", body: "" }; } else st.slides.splice(st.at, 1); paint(); dirty(); return; }
    if (what === "up" && st.at > 0) { const [x] = st.slides.splice(st.at, 1); st.slides.splice(--st.at, 0, x); paint(); dirty(); return; }
    if (what === "down" && st.at < n - 1) { const [x] = st.slides.splice(st.at, 1); st.slides.splice(++st.at, 0, x); paint(); dirty(); return; }
    if (what === "present") present(st.at);
    if (what === "rmpic") { st.slides[st.at].pics.splice(+i, 1); paint(); dirty(); return; }
    if (what === "addpic") return void addPicture();
  }

  // ---- Pictures: from the Library, or from this computer (kept beside the deck) ----
  const putPic = (url, alt) => { const sl = st.slides[st.at]; if (!sl) return; sl.pics = [...(sl.pics || []), { url, alt: alt || "" }]; paint(); dirty(); };
  function addPicture() {
    const btn = document.querySelector("[data-sl=addpic]");
    MB.menu(btn, [{ label: MB.t(T.fromLib), onClick: pickFromLibrary }, { label: MB.t(T.fromComputer), onClick: pickFromComputer }], { label: MB.t(T.picture), title: MB.t(T.picture) });
  }
  function pickFromComputer() {
    const f = document.createElement("input"); f.type = "file"; f.accept = "image/png,image/jpeg,image/gif,image/webp";
    f.addEventListener("change", async () => {
      const file = f.files?.[0]; if (!file) return;
      try {
        const r = await fetch(`/api/artifacts/${st.id}/slide-image`, { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/octet-stream" }, body: file });
        const j = await r.json().catch(() => ({}));
        if (!r.ok || !j.url) throw new Error(j.error || MB.t(T.picFailed));
        putPic(j.url, file.name.replace(/\.[^.]+$/, ""));
      } catch (e) { MB.toast?.(e?.message || MB.t(T.picFailed), { kind: "error" }); }
    });
    f.click();
  }
  async function pickFromLibrary() {
    let list = [];
    try { list = (await MB.api("GET", "/api/files?kind=image")).filter((x) => /\.(png|jpe?g|gif|webp)$/i.test(x.name)).slice(0, 60); } catch { /* shown as empty */ }
    const body = list.length ? `<div class="sl-lib">${list.map((x) => `<button type="button" class="sl-libpic" data-pic="${+x.id}" data-name="${esc(x.name)}" title="${esc(x.name)}"><img src="/api/files/${+x.id}" alt="${esc(x.name)}" loading="lazy"></button>`).join("")}</div>` : `<p class="mb-sub">${esc(MB.t(T.noPics))}</p>`;
    const dlg = MB.dialog({ title: MB.t(T.pickPic), body, actions: [{ label: MB.t(T.close) }] });
    dlg?.addEventListener("click", (e) => { const b = e.target.closest?.("[data-pic]"); if (!b) return; putPic(`/api/files/${b.dataset.pic}`, b.dataset.name.replace(/\.[^.]+$/, "")); MB.closeMenu?.(); });
  }

  // ---- Present: full screen over everything ----
  let show = null;
  function present(start) {
    if (!st?.slides.length || show) return;
    const slides = st.slides.map((x) => ({ ...x })); let i = start, showNotes = false;
    const el = document.createElement("div"); el.className = "sl-present"; el.setAttribute("role", "dialog"); el.setAttribute("aria-modal", "true"); el.setAttribute("aria-label", MB.t(T.present));
    const draw = () => { el.innerHTML = `<div class="sl-pstage">${slideHtml(slides[i], i)}</div><button type="button" class="sl-pclose k-btn" data-p="close" aria-label="${esc(MB.t(T.close))}">×</button>
      <button type="button" class="sl-pnav prev" data-p="prev" aria-label="${esc(MB.t(T.prev))}"${i ? "" : " disabled"}>‹</button><button type="button" class="sl-pnav next" data-p="next" aria-label="${esc(MB.t(T.next))}"${i < slides.length - 1 ? "" : " disabled"}>›</button>
      ${slides[i].notes ? `<button type="button" class="sl-pnotebtn k-btn" data-p="notes" aria-pressed="${showNotes}">${esc(MB.t(T.notesShow))}</button>` : ""}${slides[i].notes && showNotes ? `<div class="sl-pnotes" role="note">${esc(slides[i].notes)}</div>` : ""}<div class="sl-pcount" aria-live="polite">${esc(fill(T.slideOf, { n: i + 1, m: slides.length }))}</div>`; };
    const go = (d) => { const j = Math.min(slides.length - 1, Math.max(0, i + d)); if (j !== i) { i = j; draw(); el.querySelector("[data-p=next]:not([disabled]), [data-p=close]")?.focus?.({ preventScroll: true }); } };
    const close = () => { document.removeEventListener("keydown", key, true); try { if (document.fullscreenElement) document.exitFullscreen(); } catch { /* not full screen */ } el.remove(); show = null; st && (st.at = i, paint()); };
    const key = (e) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
      else if (["ArrowRight", "ArrowDown", "PageDown"].includes(e.key) || ([" ", "Enter"].includes(e.key) && !e.target.closest?.("button"))) { e.preventDefault(); go(1); }
      else if (e.key === "n" || e.key === "N") { showNotes = !showNotes; draw(); }
      else if (["ArrowLeft", "ArrowUp", "PageUp", "Backspace"].includes(e.key)) { e.preventDefault(); go(-1); }
    };
    el.addEventListener("click", (e) => { const b = e.target.closest("[data-p]"); if (b) { if (b.dataset.p === "close") close(); else if (b.dataset.p === "notes") { showNotes = !showNotes; draw(); } else go(b.dataset.p === "next" ? 1 : -1); } else go(e.clientX < innerWidth / 3 ? -1 : 1); });
    document.addEventListener("keydown", key, true);
    draw(); document.body.appendChild(el); show = el;
    try { el.requestFullscreen?.().catch(() => {}); } catch { /* the overlay alone is enough */ }
    el.querySelector("[data-p=close]")?.focus({ preventScroll: true });
    el.addEventListener("fullscreenchange", () => {});
    document.addEventListener("fullscreenchange", function once() { if (!document.fullscreenElement && show === el) { document.removeEventListener("fullscreenchange", once); close(); } });
  }

  // ---- Ask the Bot ----
  async function ask(text) {
    if (!text.trim()) return;
    await flush();
    try { await MB.api("POST", `/api/artifacts/${st.id}/doc/change`, { instruction: text.trim() }); MB.toast(fill(T.sent, { bot: botName() })); const q = $("sl-q"); if (q) q.value = ""; }
    catch (e) { MB.toast(e?.message || MB.t(T.failed), { kind: "error" }); }
  }

  // artifacts.js says when it has drawn a deck (file key ends with /deck)
  async function sync(key) {
    const root = $("rv-doc");
    if (!/^f\d+\/\d+\/deck$/.test(key) || !root || root.dataset.sl === key) return;
    root.dataset.sl = key;
    const [, id, ver] = key.match(/^f(\d+)\/(\d+)\//);
    let s; try { s = await MB.api("GET", `/api/artifacts/${id}/doc`); } catch { return; }
    if ($("rv-doc") !== root) return;
    const old = st && st.id === +id ? st : null;
    st = { id: +id, version: s.version, botId: s.botId, slides: split(s.text), at: old ? old.at : 0, key, editing: false, session: `s${Date.now().toString(36)}`, dirty: false, timer: 0, busy: false };
    if (startId === +id) { st.editing = true; startId = 0; }
    root.classList.add("sl-deck");
    document.querySelector(".rv-file")?.classList.add("dx-doc"); // a deck is edited, not approved: the same quiet page as a Doc
    if (+ver !== s.version) st.readonly = true;
    paint();
  }
  MB.on("fileStage", (e) => sync(e.key));
  document.addEventListener("click", (e) => { const b = e.target.closest?.("[data-sl]"); if (!b || !st) return; if (b.dataset.sl === "askform") return; e.preventDefault(); act(b.dataset.sl, b.dataset.i ?? b.dataset.k); });
  document.addEventListener("submit", (e) => { const f = e.target.closest?.("[data-sl=askform]"); if (!f) return; e.preventDefault(); ask($("sl-q")?.value || ""); });
  window.addEventListener("pagehide", () => { if (st?.dirty) { clearTimeout(st.timer); save(); } });
  let startId = 0; // a deck you just made opens ready to type
  MB.slides = { split, join, deckText: (slides) => join(slides), startEditing: (id) => { startId = +id; } };
})();
