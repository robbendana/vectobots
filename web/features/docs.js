// Feature: editable Docs. A Markdown Doc in the Library that you and its Bot both edit.
// - Edit: type in the Doc's Markdown (slice 1 shows the plain Markdown; a richer editor comes later). One Edit session is one version.
// - Select words: the select-and-reply strip (quote.js) offers "Reply"; the request goes to the Doc's Bot, who swaps that passage in place.
//   The change shows as old words struck through and new words tinted, with Keep and Put back (all of them, or one by one).
// It adds to the file page in artifacts.js and never draws a second review panel or Versions list.
(() => {
  "use strict";
  const { esc } = MB;
  // Every label in one place so it translates in one go. {n} and {bot} are filled in.
  const T = { edit: "Edit", done: "Done", saving: "Saving", saved: "Saved", notSaved: "Not saved. Trying again", send: "Send", ph: "Select words to change just that part. Or say what to add.", keep: "Keep", discard: "Discard", keptUse: "Use my words", keptSaved: "Your words from {time} were saved.", keptFound: "You have unsaved words from {time}. The Doc changed after these words. Use my words may replace those changes; they stay in Show history.", keptBack: "Your unsaved words from {time} are back.", keptChoose: "Choose Use my words or Discard for your unsaved words first.", putBack: "Put back",
    keepAll: "Keep all", putBackAll: "Put back all", show: "Show changes", hide: "Hide changes", changesOne: "1 change from {bot}", changesMany: "{n} changes from {bot}", working: "{bot} is changing this", stop: "Stop",
    merged: "{bot} changed the Doc while you typed. Both are kept.", skipped: "{n} of its changes did not fit your text and were left out.", noChange: "{bot} did not change the Doc. See the chat.",
    failed: "Could not do that", bold: "Bold", italic: "Italic", heading: "Heading", list: "List", link: "Link", format: "Format", updated: "This Doc was updated", askBot: "Ask {bot}", phBold: "bold text", phItalic: "italic text", phLink: "link text", letterBold: "B", letterItalic: "I", letterHeading: "H", letterList: "•", docText: "Doc text", linkWeb: "Only web addresses (http or https) can be a link.", plain: "Plain text", formatted: "Formatted", plainOnly: "This Doc opens as plain text so nothing in it changes.", theBot: "The Bot", linkAdd: "Add", linkPh: "Web address", selectFirst: "Select the words to change first.", was: "Before", now: "Now", download: "Download", newDoc: "New doc", cantNew: "Could not start a doc", writeMe: "Write me a document about ", olist: "Numbered list", undo: "Undo", redo: "Redo", find: "Find", words: "{n} words", wordOne: "1 word", code: "Plain text", rich: "Formatted", askName: "Ask {bot}", strike: "Strikethrough", checklist: "Checklist", quote: "Quote", codeblock: "Code block", divider: "Divider line", table: "Table", outline: "Outline", focus: "Focus mode", leaveFocus: "Leave focus mode", print: "Print", more: "More", para: "Normal text", h1: "Heading 1", h2: "Heading 2", h3: "Heading 3", showMd: "Show as plain text", showFmt: "Show formatted", readMin: "{n} min read", addRow: "Add row", addCol: "Add column", delRow: "Delete row", delCol: "Delete column", delTable: "Delete table", noHeads: "No headings yet. Make one with the heading icon." };
  const fill = (s, o) => MB.t(s).replace(/\{(\w+)\}/g, (_, k) => o[k]);
  const $ = (id) => document.getElementById(id);
  const SCOPE = "doc:";
  MB.quote?.limits(SCOPE, { cap: 4000, max: 1 });
  let cur = null; // { key, id, version, botId, text, marks }
  let wait = null; // { id, botId, since, timer }
  let listOpen = false; // the change list stays open while the page is drawn again
  let editing = null; // { id, base, session, timer, dirty }

  // Words not yet saved are kept outside the box (and across a reload), one entry per Doc, until the server has them.
  // They are sent only when the Doc is still at the version they were typed on. If it moved on (another screen, a Bot), nothing is overwritten:
  // the Doc's page says "You have unsaved words from 10:42 AM" and Rob picks Keep or Discard.
  const KEEP = "mb.docs.unsaved.";
  const keptIds = () => { try { return Object.keys(localStorage).filter((k) => k.startsWith(KEEP)).map((k) => +k.slice(KEEP.length)).filter(Boolean); } catch { return []; } };
  const stashed = (id) => { try { return JSON.parse(localStorage.getItem(KEEP + id) || "null"); } catch { return null; } };
  const stash = (id, o) => { try { if (o) localStorage.setItem(KEEP + id, JSON.stringify({ ...o, at: o.at || Date.now() })); else localStorage.removeItem(KEEP + id); } catch {} };
  const clock = (ms) => { const d = new Date(ms || Date.now()), today = d.toDateString() === new Date().toDateString(); return d.toLocaleString([], today ? { hour: "numeric", minute: "2-digit" } : { weekday: "short", hour: "numeric", minute: "2-digit" }); };
  // Words kept under the old single-slot key move to their own Doc's entry once.
  try { const old = JSON.parse(localStorage.getItem("mb.docs.unsaved") || "null"); if (old?.id && !stashed(old.id)) stash(old.id, old); localStorage.removeItem("mb.docs.unsaved"); } catch {}
  // Two tabs: while a Doc is open for typing here its kept words are not sent from another tab (a browser lock per Doc).
  let release = null, held = null;
  const freeDoc = () => { const h = held; release?.(); release = null; held = null; return h || Promise.resolve(); }; // resolves when the lock is really free
  const holdDoc = (id) => { freeDoc(); try { held = navigator.locks?.request(`mb-doc-${id}`, () => new Promise((r) => { release = r; })) || null; } catch {} };
  const inflight = new Map(); // Doc id -> the send that is running
  let flushing = false;
  async function sendKept(id) {
    const p = stashed(id); if (!p || editing?.id === id) return;
    let version;
    try { version = (await MB.api("GET", `/api/artifacts/${id}`)).currentVersion; } catch (e) { if (e?.status === 404) stash(id, null); return; } // gone: nothing to keep; any other answer (sign-in, busy, network): keep and try later
    if (editing?.id === id) return; // Rob opened Edit meanwhile: his box has the words
    if (version !== p.base) { if (cur?.id === id) paintKept(); return; } // the Doc moved on: Rob chooses, nothing is overwritten
    try {
      const r = await MB.api("POST", `/api/artifacts/${id}/doc/save`, { text: p.text, base: p.base, session: p.session });
      const now = stashed(id); if (now && now.text === p.text) { stash(id, null); MB.toast(fill(T.keptSaved, { time: clock(p.at) })); } // typed more meanwhile: that stays kept
      if (cur && cur.id === id && !editing) { cur.version = r.version; cur.text = r.text; redraw(); }
    } catch {}
  }
  function flushOne(id) {
    if (inflight.has(id)) return inflight.get(id);
    const run = () => sendKept(id);
    const pr = (navigator.locks ? navigator.locks.request(`mb-doc-${id}`, { ifAvailable: true }, (lock) => (lock ? run() : null)) : run()).finally(() => inflight.delete(id));
    inflight.set(id, pr); return pr;
  }
  async function flush() { // all Docs with kept words
    if (flushing) return;
    flushing = true;
    try { for (const id of keptIds()) await flushOne(id); } finally { flushing = false; }
  }
  // Where the caret is in the Markdown (not in the page): a marker is put at the caret, the page is turned into Markdown, and the marker is found.
  function mdCaret(sent) {
    const e = $("dx-ta"); if (!e || !editing?.rich) return -1;
    const s = getSelection(); if (!s.rangeCount || !e.contains(s.anchorNode)) return -1;
    const M = "\uE000", r = s.getRangeAt(0).cloneRange(); r.collapse(true); const m = document.createTextNode(M);
    try { r.insertNode(m); const md = toMd(e, false); let at = md.indexOf(M); if (at >= 0 && md.replace(M, "") !== sent) { let k = 0; while (k < at && md[k] === sent[k]) k++; at = k; } return at; } catch { return -1; } finally { const par = m.parentNode; m.remove(); par?.normalize?.(); }
  }
  function mdMap(sent, now, at) { // the same place in the text that came back: the start and end that did not change keep their place
    if (at < 0) return now.replace(/\n+$/, "").length;
    let p = 0; const lim = Math.min(sent.length, now.length); while (p < lim && sent[p] === now[p]) p++;
    let q = 0; while (q < lim - p && sent[sent.length - 1 - q] === now[now.length - 1 - q]) q++;
    return at <= p ? at : at >= sent.length - q ? now.length - (sent.length - at) : now.length - q;
  }
  function paintKept() { // the notice on a Doc whose kept words are older than the Doc
    $("dx-kept")?.remove();
    const p = cur && !editing ? stashed(cur.id) : null;
    if (!p || p.base === cur.version) return;
    const n = document.createElement("div"); n.id = "dx-kept"; n.className = "dx-kept"; n.setAttribute("role", "group");
    n.innerHTML = `<span>${esc(fill(T.keptFound, { time: clock(p.at) }))}</span><button type="button" class="k-btn" data-dx="keptkeep">${esc(T.keptUse)}</button><button type="button" class="k-btn danger" data-dx="keptdrop">${esc(T.discard)}</button>`;
    $("dx-tools")?.insertAdjacentElement("afterend", n);
  }
  const botName = (id) => MB.bot?.(id)?.name || T.theBot;
  const isMd = (k) => /^f\d+\/\d+\/md$/.test(k);

  // artifacts.js says when it has drawn a file: no page-wide observer.
  async function sync(key, tries = 0) {
    const art = $("rv-doc");
    if (!isMd(key) || !art || art.dataset.dx === key) return;
    if (art.textContent.trim() === "Loading…") { if (tries < 25) setTimeout(() => sync(key, tries + 1), 200); return; }
    art.dataset.dx = key;
    const [, id, ver] = key.match(/^f(\d+)\/(\d+)\//);
    let s;
    try { s = await MB.api("GET", `/api/artifacts/${id}/doc`); } catch { return; }
    if ($("rv-doc") !== art || +ver !== s.version) return; // an older version is view only; Show history restores it
    cur = { key, id: +id, version: s.version, botId: s.botId, text: s.text, marks: s.marks || [] };
    if (wait && wait.id === cur.id && cur.version > wait.since) stopWait();
    document.querySelector(".rv-file")?.classList.add("dx-doc"); // a Doc has no Approve, Comment or Reject: you edit it, and Keep or Put back answers a change
    art.dataset.quotable = ""; art.dataset.quoteScope = `${SCOPE}${cur.id}`; art.dataset.who = botName(cur.botId); art.dataset.author = cur.botId;
    markChanges(art);
    if (editing && editing.id === cur.id) { paintTools(art); const info = editing.lastCaret; mountEditor(editing.last ?? cur.text, editing.rich); restoreCaret(info); return; } // the page was drawn again under the editor: put it back, nothing lost
    paintTools(art); paintBar(); paintAsk();
    if (autoEdit === cur.id) { autoEdit = 0; startEdit(); return; }
    if (!editing && stashed(cur.id)) { const p = stashed(cur.id); if (p.base === cur.version) flush(); else paintKept(); } // words typed before the app was left or the network dropped
  }
  MB.on("fileStage", (e) => sync(e.key));
  MB.on("status", (e) => { if (wait && e.botId === wait.botId && e.working) wait.seen = true; if (wait && wait.seen && e.botId === wait.botId && !e.working) { const w = wait; stopWait(); refreshLater(w); } });
  async function refreshLater(w) {
    if (editing) return; // never redraw the page under Rob's fingers; it refreshes after Done
    await redraw();
    setTimeout(() => { if (cur && cur.id === w.id && cur.version <= w.since) MB.toast(fill(T.noChange, { bot: botName(w.botId) })); }, 600);
  }

  // ---- changes waiting for Keep or Put back ------------------------------------------------
  const plain = (s) => String(s).replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/^\s*(?:[-*+]|\d+[.)]|#{1,6}|>)\s+/gm, "").replace(/[*_`]/g, "").replace(/\s+/g, " ").trim();
  function markChanges(art) { // a change inside one text node gets tinted in place; any other is shown in the list
    for (const m of cur.marks) {
      const want = plain(m.new);
      if (!want) continue;
      const w = document.createTreeWalker(art, NodeFilter.SHOW_TEXT);
      let n;
      while ((n = w.nextNode())) {
        const i = n.nodeValue.indexOf(want);
        if (i < 0 || n.parentElement.closest(".dx-ins")) continue;
        const mid = n.splitText(i); mid.splitText(want.length);
        const ins = document.createElement("mark"); ins.className = "dx-ins"; mid.parentNode.insertBefore(ins, mid); ins.appendChild(mid);
        break;
      }
    }
  }
  function paintBar() {
    $("dx-bar")?.remove();
    if (!cur?.marks.length) return;
    const open = listOpen;
        const bar = document.createElement("div"); bar.id = "dx-bar"; bar.className = "dx-bar"; bar.setAttribute("role", "group");
    bar.innerHTML = `<div class="dx-barrow"><span class="dx-bl">${esc(fill(cur.marks.length === 1 ? T.changesOne : T.changesMany, { n: cur.marks.length, bot: botName(cur.botId) }))}</span><button type="button" class="k-btn" data-dx="toggle" aria-expanded="${open}">${esc(open ? T.hide : T.show)}</button>
      <button type="button" class="k-btn" data-dx="putback">${esc(T.putBackAll)}</button><button type="button" class="k-btn primary" data-dx="keep">${esc(T.keepAll)}</button></div>
      <ol class="dx-list" id="dx-list"${open ? "" : " hidden"}>${cur.marks.map((m, i) => `<li><div class="dx-was"><b>${esc(T.was)}</b> <del>${esc(plain(m.old) || "—")}</del></div><div class="dx-now"><b>${esc(T.now)}</b> <ins>${esc(plain(m.new) || "—")}</ins></div>
        <div class="dx-li"><button type="button" class="k-btn" data-dx="putback" data-i="${i}">${esc(T.putBack)}</button><button type="button" class="k-btn" data-dx="keep" data-i="${i}">${esc(T.keep)}</button></div></li>`).join("")}</ol>`;
    ($("rv-stage") || $("rv-doc"))?.appendChild(bar);
  }
  async function act(kind, i) {
    if (!cur) return;
    const m = i == null ? null : cur.marks[i]; // the change the person saw: the server refuses if the list moved since
    const body = i == null ? { count: cur.marks.length } : { index: i, new: m?.new ?? "", old: m?.old ?? "" };
    try { await MB.api("POST", `/api/artifacts/${cur.id}/doc/${kind}`, body); } catch (e) { MB.toast(e?.message || T.failed, { kind: "error" }); }
    redraw();
  }
  async function redraw() { if (editing) return; await MB.review?.refreshOpen?.(); MB.review?.reload?.(); } // never while Rob is typing: Done draws the page again

  // ---- Edit: the formatted page, typed in place ---------------------------------------------
  // The Doc is stored as Markdown. Edit shows it as the same formatted page you read, and turns it back into Markdown on every save.
  // If a Doc holds something the formatted editor cannot write back exactly (a table, say), it opens as plain Markdown instead.
  const kids = (n) => Array.from(n.childNodes);
  const KNOWN_BLOCK = /^(P|DIV|H[1-6]|UL|OL|BLOCKQUOTE|PRE|HR)$/, KNOWN_INLINE = /^(SPAN|STRONG|B|EM|I|A|CODE|BR|S|STRIKE|DEL)$/, TABLEISH = /^(TABLE|THEAD|TBODY|TFOOT|TR|TD|TH|FIGURE|SECTION|ARTICLE)$/;
  const hasBlock = (n) => kids(n).some((k) => k.nodeType === 1 && (KNOWN_BLOCK.test(k.tagName) || TABLEISH.test(k.tagName)));
  function inl(n) { // inline pieces to Markdown; a line break is one newline (the app draws that as a break)
    let out = "";
    for (const c of kids(n)) {
      if (c.nodeType === 3) { out += c.nodeValue.replace(/ /g, " "); continue; }
      if (c.nodeType !== 1) continue;
      const t = c.tagName;
      if (t === "BR") { out += "\n"; continue; }
      const x = inl(c);
      if (t === "STRONG" || t === "B" || t === "EM" || t === "I") {
        const m = x.match(/^(\s*)([\s\S]*?)(\s*)$/), mark = t === "STRONG" || t === "B" ? "**" : "*";
        out += !m[2] ? x : m[2].includes("\n") ? m[1] + m[2].split("\n").map((seg) => (seg.trim() ? `${mark}${seg.trim()}${mark}` : seg)).join("\n") + m[3] : `${m[1]}${mark}${m[2]}${mark}${m[3]}`;
      } else if (t === "S" || t === "STRIKE" || t === "DEL") { const m = x.match(/^(\s*)([\s\S]*?)(\s*)$/); out += m[2] && !m[2].includes("\n") ? `${m[1]}~~${m[2]}~~${m[3]}` : x; }
      else if (t === "CODE") out += "`" + c.textContent + "`";
      else if (t === "A") out += c.getAttribute("href") ? `[${x}](${c.getAttribute("href")})` : x;
      else out += x;
    }
    return out;
  }
  function preText(n) { let o = ""; for (const c of kids(n)) o += c.nodeType === 3 ? c.nodeValue : c.tagName === "BR" ? "\n" : c.nodeType === 1 ? preText(c) : ""; return o; }
  function list(n) {
    const ord = n.tagName === "OL", rows = [];
    kids(n).filter((c) => c.tagName === "LI").forEach((li, i) => {
      const mark = ord ? `${i + 1}. ` : li.dataset?.tk != null ? `- [${li.dataset.tk === "1" ? "x" : " "}] ` : "- ", pad = " ".repeat(mark.length), pieces = [], nested = [];
      let buf = "";
      for (const c of kids(li)) {
        if (c.tagName === "UL" || c.tagName === "OL") nested.push(list(c));
        else if (c.tagName === "P" || c.tagName === "DIV") { if (buf) { pieces.push(buf); buf = ""; } pieces.push(inl(c)); }
        else buf += inl({ childNodes: [c] }); // bold, a link or code inside the item joins its words with no extra spaces
      }
      if (buf) pieces.push(buf);
      rows.push(mark + pieces.join(" ").replace(/\s*\n+\s*/g, " ").trim());
      for (const r of nested) rows.push(...r.split("\n").map((l) => pad + l));
    });
    return rows.join("\n");
  }
  // A table is written as a Markdown table: a header row, a line of dashes, then the rows. Cells hold plain words (bold and links stay).
  function tableMd(tb) {
    const rows = Array.from(tb.querySelectorAll("tr")).map((tr) => Array.from(tr.children).filter((x) => /^(TD|TH)$/.test(x.tagName)).map((c) => inl(c).replace(/\s*\n+\s*/g, " ").replace(/\|/g, "/").trim()));
    if (!rows.length || !rows[0].length) return null;
    const w = rows[0].length; if (rows.some((r) => r.length !== w)) return null;
    const line = (r) => `| ${r.map((c) => c || " ").join(" | ")} |`;
    return [line(rows[0]), `| ${rows[0].map(() => "---").join(" | ")} |`, ...rows.slice(1).map(line)].join("\n");
  }
  // strict (used only to decide whether a Doc may open formatted): null when something cannot be written back exactly.
  // Not strict (every save): anything unknown is written as its words, so what Rob typed is never dropped.
  function toMd(root, strict) {
    const out = []; let loose = "";
    const flushLoose = () => { const x = loose.replace(/^\s+|\s+$/g, ""); if (x) out.push(x.replace(/\n{3,}/g, "\n\n")); loose = ""; };
    const walk = (parent) => {
      for (const c of kids(parent)) {
        if (c.nodeType === 3) { loose += c.nodeValue.replace(/ /g, " "); continue; }
        if (c.nodeType !== 1) continue;
        const t = c.tagName;
        if (KNOWN_INLINE.test(t)) { loose += inl({ childNodes: [c] }); continue; }
        if (!KNOWN_BLOCK.test(t) && !TABLEISH.test(t)) { if (strict) throw 0; loose += inl({ childNodes: [c] }); continue; }
        flushLoose();
        if (/^H[1-6]$/.test(t)) out.push(`${"#".repeat(+t[1])} ${inl(c).replace(/\n+/g, " ").trim()}`);
        else if (t === "P" || t === "DIV") { if (hasBlock(c)) walk(c); else { const x = inl(c).replace(/\s+$/, ""); if (x.trim()) out.push(x.replace(/\n{3,}/g, "\n\n")); } }
        else if (t === "UL" || t === "OL") out.push(list(c));
        else if (t === "BLOCKQUOTE") { const sub = toMd(c, strict); if (sub === null) throw 0; out.push(sub.trim().split("\n").map((l) => `> ${l}`.trimEnd()).join("\n")); }
        else if (t === "PRE") out.push("```\n" + preText(c).replace(/\n$/, "") + "\n```");
        else if (t === "HR") out.push("---");
        else if (t === "TABLE") { const md = tableMd(c); if (md === null) { if (strict) throw 0; walk(c); flushLoose(); } else out.push(md); }
        else { if (strict) throw 0; walk(c); flushLoose(); } // a table and the like: its words, one paragraph each
      }
    };
    try { walk(root); flushLoose(); } catch { return null; }
    return out.join("\n\n") + (out.length ? "\n" : "");
  }
  const page = (md) => (MB.review?.mdPage ? MB.review.mdPage(md) : "");
  const canon = (m) => String(m).replace(/\r\n?/g, "\n").split("\n").map((l) => l.replace(/\s+$/, "")).filter((l) => l.trim()).join("\n");
  // Does the formatted editor write this Markdown back as the same page AND the same words? (Blank lines between blocks may differ.)
  function holds(md, exact) { // exact: a Bot change is waiting, so even the blank lines must come back the same (its words are found by exact text)
    if (!MB.review?.mdPage) return false;
    const html = page(md); if (!html && md.trim()) return false;
    const box = document.createElement("div"); box.innerHTML = html;
    const back = toMd(box, true);
    return back !== null && page(back) === html && canon(back) === canon(md) && (!exact || (!md.includes("\r") && back.replace(/\n+$/, "") === md.replace(/\n+$/, "")));
  }
  const val = () => { const e = $("dx-ta"); if (!e) return ""; return editing?.rich ? toMd(e, false) : e.value; };
  const boxText = () => { const e = $("dx-ta"); return !e ? "" : editing?.rich ? e.textContent : e.value; };
  function caret() { // where the caret is, as a count of characters, so it can be put back after the box is drawn again
    const e = $("dx-ta"); if (!e) return -1;
    if (!editing?.rich) return e.selectionStart;
    const s = getSelection(); if (!s.rangeCount || !e.contains(s.anchorNode)) return -1;
    const r = document.createRange(); r.selectNodeContents(e); r.setEnd(s.anchorNode, s.anchorOffset); return r.toString().length;
  }
  // The caret is remembered with the text it was in. When the text changes (a Bot's change merged in), the caret moves with the words around it:
  // text before the change stays, text after the change shifts by what the change added or removed.
  function caretInfo() { const c = caret(); if (c < 0) return null; const t = boxText(); return { c, t, before: t.slice(Math.max(0, c - 24), c), after: t.slice(c, c + 24) }; }
  function putCaret(n) {
    const e = $("dx-ta"); if (!e || n < 0) return;
    if (!editing?.rich) { e.setSelectionRange(Math.min(n, e.value.length), Math.min(n, e.value.length)); return; }
    const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); let node, left = n;
    while ((node = w.nextNode())) { if (left <= node.nodeValue.length) { const r = document.createRange(); r.setStart(node, left); r.collapse(true); const s = getSelection(); s.removeAllRanges(); s.addRange(r); return; } left -= node.nodeValue.length; }
  }
  function restoreCaret(info, same) {
    if (!info) return;
    const t = boxText(), o = info.t; let at = info.c;
    if (o === t) { putCaret(at); return; }
    let p = 0; const lim = Math.min(o.length, t.length);
    while (p < lim && o[p] === t[p]) p++;
    let q = 0; while (q < lim - p && o[o.length - 1 - q] === t[t.length - 1 - q]) q++;
    const sameKind = o.length > 0 && (same || p + q > o.length * 0.5); // the same text with a change in it (not a switch between the page and its Markdown)
    if (sameKind) at = info.c <= p ? info.c : info.c >= o.length - q ? t.length - (o.length - info.c) : t.length - q;
    else { // another form of the same words: find the words around the caret
      const b = info.before ? t.indexOf(info.before) : -1, a2 = info.after ? t.indexOf(info.after) : -1;
      at = b >= 0 ? b + info.before.length : a2 >= 0 ? a2 : Math.min(info.c, t.length);
    }
    putCaret(Math.max(0, Math.min(at, t.length)));
  }
  const setVal = (md) => { const e = $("dx-ta"); if (!e) return; const info = caretInfo(); if (editing?.rich) { e.innerHTML = page(md); editing.last = md; } else e.value = md; restoreCaret(info, true); count(); finder?.refresh(); };
  MB.docs = { toMd: (html, strict) => { const b = document.createElement("div"); b.innerHTML = html; return toMd(b, strict); }, holds }; // for the checks

  function paintTools(art) {
    $("dx-tools")?.remove(); $("dx-modeunder")?.remove(); $("dx-foot")?.remove();
    const t = document.createElement("div"); t.id = "dx-tools"; t.className = "dx-tools";
    const E = MB.ed;
    t.innerHTML = `<div class="ed-bar"><span class="dx-st" id="dx-st" role="status"></span><span class="ed-gap"></span><span class="ed-g">${E.btn("outline", T.outline, 'data-dx="outline" aria-pressed="false"')}${E.btn("ask", fill(T.askBot, { bot: botName(cur?.botId) }), 'data-dx="ask" aria-haspopup="true"')}${E.btn("download", MB.exportLabel?.() || T.download, 'data-dx="dl" aria-haspopup="menu"')}${E.btn("pencil", T.edit, 'data-dx="edit"')}</span></div>`;
    art.parentElement.insertBefore(t, art);
  }
  const status = (t) => { const s = $("dx-st"); if (s) s.textContent = t; };
  const FMT = [["heading", "heading"], ["bold", "bold"], ["italic", "italic"], ["strike", "strike"], ["list", "ul"], ["checklist", "checklist"], ["quote", "quote"], ["link", "link"]];
  let finder = null;
  function paintEditTools() {
    const rich = editing.rich, E = MB.ed;
    const t = $("dx-tools"); t.classList.add("dx-editing");
    t.innerHTML = `<div class="ed-bar dx-row1"><span class="ed-g dx-fmt" role="group" aria-label="${esc(T.format)}">${FMT.map(([k, ic]) => E.btn(ic, T[k], `data-dx="fmt" data-f="${k}" aria-pressed="false"`, `dx-f-${k}`)).join("")}</span><span class="ed-sep" aria-hidden="true"></span><span class="ed-g">${E.btn("undo", T.undo, 'data-dx="undo"')}${E.btn("redo", T.redo, 'data-dx="redo"')}</span><span class="ed-sep" aria-hidden="true"></span><span class="ed-g">${E.btn("find", T.find, 'data-dx="find"')}${E.btn("outline", T.outline, 'data-dx="outline" aria-pressed="false"')}${E.btn("more", T.more, 'data-dx="more" aria-haspopup="menu"')}</span><span class="ed-gap"></span>${E.btn("check", T.done, 'data-dx="done"', "done dx-done")}</div>${E.find.html()}<div class="dx-note" id="dx-note" role="note" hidden></div>`;
    $("dx-modeunder")?.remove(); $("dx-foot")?.remove();
    const f = document.createElement("div"); f.id = "dx-foot"; f.className = "ed-foot"; f.innerHTML = `<span class="dx-st" id="dx-st" role="status"></span><span id="dx-wc"></span>`;
    $("rv-doc").insertAdjacentElement("afterend", f);
    finder = E.find.wire(t, findApi());
    count(); pressed(); if ($("dx-outline")) toggleOutline(true);
  }
  // The words and the characters, drawn in the footer.
  function count() {
    if ($("dx-outline")) paintOutline();
    const w = $("dx-wc"); if (!w || !editing) return;
    const t = boxText(), n = (t.match(/\S+/g) || []).length;
    w.textContent = (n === 1 ? T.wordOne : fill(T.words, { n })) + (n ? " · " + fill(T.readMin, { n: Math.max(1, Math.ceil(n / 200)) }) : "");
  }
  // ---- Undo and Redo: the Markdown at each pause in typing and after each format button. Not the browser's own, so the formatted and plain boxes share one history.
  const snap = () => {
    const ed = editing; if (!ed || !$("dx-ta")) return;
    clearTimeout(ed.snapT);
    const md = val(); ed.hist ||= [md]; ed.hi ??= 0;
    if (md === ed.hist[ed.hi]) return;
    ed.hist.splice(ed.hi + 1); ed.hist.push(md); if (ed.hist.length > 200) ed.hist.shift(); ed.hi = ed.hist.length - 1;
  };
  function histGo(d) {
    const ed = editing; if (!ed || !$("dx-ta")) return;
    snap();
    const j = ed.hi + d; if (j < 0 || j >= ed.hist.length) return;
    ed.hi = j; setVal(ed.hist[j]);
    ed.hist[j] = val();
    const e = $("dx-ta"); e.dispatchEvent(new Event("input", { bubbles: true })); e.focus({ preventScroll: true });
  }
  // ---- Find: marks every match with the page's own highlight (no change to the text) and moves between them.
  function findApi() {
    let hits = [];
    const hl = (cur_) => { try { CSS.highlights.set("ed-find", new Highlight(...hits)); if (cur_ >= 0) CSS.highlights.set("ed-find-cur", new Highlight(hits[cur_])); else CSS.highlights.delete("ed-find-cur"); } catch {} };
    const clear = () => { hits = []; try { CSS.highlights.delete("ed-find"); CSS.highlights.delete("ed-find-cur"); } catch {} };
    return {
      clear,
      search(q) {
        clear(); const e = $("dx-ta"); if (!e || !q) return 0;
        const needle = q.toLowerCase();
        if (!editing?.rich) { const v = e.value.toLowerCase(); let i = -1; while ((i = v.indexOf(needle, i + 1)) >= 0) hits.push({ start: i, end: i + needle.length }); return hits.length; }
        const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); let n;
        while ((n = w.nextNode())) { const v = n.nodeValue.toLowerCase(); let i = -1; while ((i = v.indexOf(needle, i + 1)) >= 0) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + needle.length); hits.push(r); } }
        hl(-1); return hits.length;
      },
      show(i) {
        const e = $("dx-ta"), h = hits[i]; if (!e || !h) return;
        if (!editing?.rich) { if (document.activeElement?.id !== "ed-q") e.focus({ preventScroll: true }); e.setSelectionRange(h.start, h.end); const lh = parseFloat(getComputedStyle(e).lineHeight) || 24; e.scrollTop = Math.max(0, (e.value.slice(0, h.start).split("\n").length - 3) * lh); return; }
        hl(i); h.startContainer.parentElement?.scrollIntoView({ block: "center" });
      },
    };
  }
  function pressed() { // B, I, H and the list show as pressed when the caret is in that kind of text
    if (!editing?.rich) return;
    const q = (c) => { try { return document.queryCommandState(c); } catch { return false; } };
    let block = ""; try { block = String(document.queryCommandValue("formatBlock")); } catch {}
    const on = { bold: q("bold") && !/^h[1-6]$/i.test(block), italic: q("italic"), heading: /^h[1-6]$/i.test(block), list: q("insertUnorderedList"), olist: q("insertOrderedList"), strike: q("strikeThrough"), checklist: !!inLi()?.dataset.tk, quote: !!inTag("BLOCKQUOTE") };
    for (const [k, v] of Object.entries(on)) document.querySelectorAll(`[data-dx=fmt][data-f=${k}]`).forEach((b) => { b.setAttribute("aria-pressed", String(!!v)); b.classList.toggle("on", !!v); });
  }
  document.addEventListener("selectionchange", () => { if (editing?.rich && document.activeElement === $("dx-ta")) { pressed(); editing.lastCaret = caretInfo(); } });
  function keepNow() { // the words typed so far are kept outside the box (also when Rob leaves)
    clearTimeout(editing?.keep);
    if (!editing?.dirty || !$("dx-ta")) return;
    const text = val(); editing.last = text;
    stash(editing.id, { id: editing.id, text, base: editing.base, session: editing.session });
  }
  const note = (t) => { const n = $("dx-note"); if (n) { n.textContent = t || ""; n.hidden = !t; } };
  function mountEditor(md, rich, why) {
    const art = $("rv-doc"); editing.rich = rich; editing.last = md; delete art.dataset.quotable; // no select-and-reply while typing
    if (rich) {
      art.innerHTML = `<div id="dx-ta" class="dx-rich md" contenteditable="true" role="textbox" aria-multiline="true" spellcheck="true" aria-label="${esc(T.docText)}">${page(md)}</div>`;
      try { document.execCommand("defaultParagraphSeparator", false, "p"); } catch {}
    } else {
      art.innerHTML = `<textarea id="dx-ta" class="dx-ta" spellcheck="true" aria-label="${esc(T.docText)}"></textarea>`;
      $("dx-ta").value = md;
    }
    const e = $("dx-ta");
    e.addEventListener("input", () => { editing.dirty = true; count(); finder?.refresh(); clearTimeout(editing.snapT); editing.snapT = setTimeout(snap, 500); status(T.saving); clearTimeout(editing.keep); editing.keep = setTimeout(keepNow, 300); clearTimeout(editing.timer); editing.timer = setTimeout(save, 1200); });
    // Leaving the box (a tap on another page, a link, the back button) saves at once, so the last second of typing is never lost.
    e.addEventListener("blur", () => { if (editing?.dirty) { keepNow(); save(); } });
    // Pasted words arrive as plain text, so nothing foreign gets into the Doc.
    e.addEventListener("paste", (ev) => { if (!editing?.rich) return; ev.preventDefault(); document.execCommand("insertText", false, ev.clipboardData?.getData("text/plain") || ""); });
    // Dropped pieces of other pages, quoted pastes and underline or strike-through are not part of a Doc: only plain words come in.
    e.addEventListener("drop", (ev) => { if (!editing?.rich) return; ev.preventDefault(); const t = ev.dataTransfer?.getData("text/plain"); if (t) document.execCommand("insertText", false, t); });
    e.addEventListener("beforeinput", (ev) => {
      if (!editing?.rich) return;
      if (/^(insertFromDrop|insertFromPasteAsQuotation|formatUnderline|formatStrikeThrough|formatSuperscript|formatSubscript)$/.test(ev.inputType)) { if (!(ev.inputType === "formatStrikeThrough" && editing.okStrike)) ev.preventDefault(); }
      else if (ev.inputType === "insertParagraph" && getSelection().anchorNode?.parentElement?.closest("pre")) { ev.preventDefault(); document.execCommand("insertText", false, "\n"); }
    });
    e.addEventListener("keydown", (ev) => { // Ctrl or Cmd: Z undo, Shift+Z or Y redo, F find
      if (!(ev.ctrlKey || ev.metaKey) || ev.altKey) return; const k = ev.key.toLowerCase();
      if (k === "z") { ev.preventDefault(); histGo(ev.shiftKey ? 1 : -1); } else if (k === "y") { ev.preventDefault(); histGo(1); } else if (k === "f") { ev.preventDefault(); finder?.open(); }
    });
    wireBlocks(e);
    $("dx-bar")?.remove(); $("dx-ask")?.classList.remove("open"); // Keep and Put back wait until Done, so the page is never drawn under his fingers
    paintEditTools(); note(why); if (editing.hist) snap(); else { editing.hist = [val()]; editing.hi = 0; }
    e.focus({ preventScroll: true }); $("dx-tools")?.scrollIntoView({ block: "nearest" });
  }
  async function startEdit(kept) { // kept: the entry Rob chose to keep after the Doc moved on
    const art = $("rv-doc"); if (!art || !cur) return;
    const id0 = cur.id; if (inflight.has(id0)) { await inflight.get(id0); if (!cur || cur.id !== id0 || editing || !$("rv-doc")) return; } // a send of his kept words is running: let it end first
    if (kept && !stashed(cur.id)) return; // discarded while we waited
    let k = kept ? stashed(cur.id) : stashed(cur.id);
    if (k && !kept && k.base !== cur.version) { MB.toast(T.keptChoose); paintKept(); return; } // nothing is overwritten until Rob picks
    $("dx-kept")?.remove();
    editing = { id: cur.id, base: kept ? kept.base : cur.version, session: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`, timer: 0, dirty: false };
    if (k) { editing.dirty = true; editing.fromKept = !!kept; if (!kept) editing.session = k.session; stash(cur.id, { id: cur.id, text: k.text, base: editing.base, session: editing.session, at: k.at }); } // Keep sends the version the words were typed on, so the Doc's own Bot changes are carried into them
    holdDoc(cur.id);
    const first = k ? k.text : cur.text, fits = holds(first, cur.marks?.length > 0);
    mountEditor(first, fits, fits ? "" : T.plainOnly);
    if (k) { status(fill(T.keptBack, { time: clock(k.at) })); clearTimeout(editing.timer); editing.timer = setTimeout(save, 1200); }
  }
  function switchMode() { // formatted <-> plain Markdown, same words
    if (!editing) return;
    const md = val();
    if (editing.rich) { mountEditor(md, false); return; }
    if (!holds(md, editing.exact || cur?.marks?.length > 0)) { note(T.plainOnly); return; }
    mountEditor(md, true);
  }
  // Format buttons. In the formatted editor they act on the page; in plain Markdown they put the marks around the selection.
  function fmt(kind) {
    const e = $("dx-ta"); if (!e) return;
    if (editing?.rich) return richFmt(kind, e);
    const ta = e, a = ta.selectionStart, b = ta.selectionEnd, v = ta.value, sel = v.slice(a, b);
    const wrap = (l, r, ph) => { const t = sel || ph; ta.value = v.slice(0, a) + l + t + r + v.slice(b); ta.setSelectionRange(a + l.length, a + l.length + t.length); };
    const lineStart = v.lastIndexOf("\n", a - 1) + 1;
    const prefix = (p) => { // a second tap takes the marker off again
      if (v.startsWith(p, lineStart)) { ta.value = v.slice(0, lineStart) + v.slice(lineStart + p.length); ta.setSelectionRange(Math.max(lineStart, a - p.length), Math.max(lineStart, b - p.length)); }
      else { ta.value = v.slice(0, lineStart) + p + v.slice(lineStart); ta.setSelectionRange(a + p.length, b + p.length); }
    };
    if (kind === "bold") wrap("**", "**", T.phBold);
    else if (kind === "italic") wrap("*", "*", T.phItalic);
    else if (kind === "heading") prefix("## ");
    else if (kind === "list") prefix("- ");
    else if (kind === "olist") prefix("1. ");
    else if (kind === "strike") wrap("~~", "~~", T.phItalic);
    else if (kind === "checklist") prefix("- [ ] ");
    else if (kind === "quote") prefix("> ");
    else if (kind === "codeblock") { const t = sel || ""; ta.value = v.slice(0, a) + "```\n" + t + "\n```" + v.slice(b); ta.setSelectionRange(a + 4, a + 4 + t.length); }
    else if (kind === "hr") { const ins = (lineStart === a ? "" : "\n") + "\n---\n\n"; ta.value = v.slice(0, a) + ins + v.slice(b); ta.setSelectionRange(a + ins.length, a + ins.length); }
    else if (kind === "table") { const ins = (lineStart === a ? "" : "\n") + "| A | B | C |\n| --- | --- | --- |\n|   |   |   |\n|   |   |   |\n"; ta.value = v.slice(0, a) + ins + v.slice(b); ta.setSelectionRange(a + ins.length, a + ins.length); }
    else if (kind.startsWith("h") && /^h[0-3]$/.test(kind)) { const n = +kind[1]; const m = /^#{1,6} /.exec(v.slice(lineStart)); const cut = m ? m[0].length : 0, add = n ? "#".repeat(n) + " " : ""; ta.value = v.slice(0, lineStart) + add + v.slice(lineStart + cut); ta.setSelectionRange(a - cut + add.length, b - cut + add.length); }
    else if (kind === "link") { const t = sel || T.phLink; ta.value = v.slice(0, a) + `[${t}](https://)` + v.slice(b); const s0 = a + t.length + 3; ta.setSelectionRange(s0, s0 + 8); }
    ta.focus(); ta.dispatchEvent(new Event("input", { bubbles: true }));
  }
  let savedRange = null;
  // The block the caret is in (loose words at the top of the box are gathered into one paragraph first).
  function blockOf(e) {
    const sel = getSelection(); if (!sel.rangeCount) return null;
    let n = sel.anchorNode; if (!e.contains(n) || n === e) return null;
    while (n.parentNode !== e) n = n.parentNode;
    if (n.nodeType === 1 && /^(P|DIV|H[1-6]|UL|OL|BLOCKQUOTE|PRE|HR)$/.test(n.tagName)) return n;
    const p = document.createElement("p"); let first = n, last = n;
    while (first.previousSibling && !(first.previousSibling.nodeType === 1 && /^(P|DIV|H[1-6]|UL|OL|BLOCKQUOTE|PRE|HR)$/.test(first.previousSibling.tagName))) first = first.previousSibling;
    while (last.nextSibling && !(last.nextSibling.nodeType === 1 && /^(P|DIV|H[1-6]|UL|OL|BLOCKQUOTE|PRE|HR)$/.test(last.nextSibling.tagName))) last = last.nextSibling;
    e.insertBefore(p, first); for (let x = first; x; ) { const nx = x === last ? null : x.nextSibling; p.appendChild(x); x = nx; }
    return p;
  }
  function retag(el, tag) { const n = document.createElement(tag); while (el.firstChild) n.appendChild(el.firstChild); el.replaceWith(n); return n; }
  function richFmt(kind, e) {
    e.focus({ preventScroll: true });
    const ex = (c, v) => document.execCommand(c, false, v);
    if (richBlock(kind, e)) { e.dispatchEvent(new Event("input", { bubbles: true })); snap(); pressed(); return; }
    if (kind === "bold") ex("bold");
    else if (kind === "italic") ex("italic");
    else if (kind === "link") { openLinkRow(); return; }
    else if (kind === "heading" || kind === "list" || kind === "olist") {
      const want = kind === "olist" ? "OL" : "UL";
      const at = caret(), blk = blockOf(e); if (!blk) return;
      const li = (() => { let n = getSelection().anchorNode; while (n && n !== e && n.tagName !== "LI") n = n.parentNode; return n && n.tagName === "LI" ? n : null; })();
      if (kind === "heading") {
        if (li) return; // a heading does not go inside a list item
        if (/^H[1-6]$/.test(blk.tagName)) retag(blk, "p"); else if (/^(P|DIV)$/.test(blk.tagName)) retag(blk, "h2");
      } else if (li && li.parentNode.tagName !== want && !li.parentNode.parentNode?.closest?.("li")) { // a bulleted list becomes a numbered one, and back
        retag(li.parentNode, want.toLowerCase());
      } else if (li) { // a second tap turns this item back into a paragraph (items above and below stay lists)
        const list = li.parentNode;
        if (li.querySelector("ul, ol") || list.parentNode.tagName === "LI") return; // nested lists stay as they are: nothing moves
        const p = document.createElement("p"); while (li.firstChild) p.appendChild(li.firstChild);
        const later = []; for (let n = li.nextElementSibling; n; n = n.nextElementSibling) later.push(n);
        let tail = null; if (later.length) { tail = document.createElement(list.tagName.toLowerCase()); later.forEach((n) => tail.appendChild(n)); }
        li.remove(); list.after(p); if (tail) p.after(tail); if (!list.children.length) list.remove();
      } else if (/^(P|DIV|H[1-6])$/.test(blk.tagName)) {
        const ul = document.createElement(want.toLowerCase()), it = document.createElement("li");
        while (blk.firstChild) it.appendChild(blk.firstChild);
        ul.appendChild(it); blk.replaceWith(ul);
      }
      putCaret(at);
    }
    e.dispatchEvent(new Event("input", { bubbles: true }));
    snap(); pressed();
  }

  // ---- The richer blocks: strike-through, checklist, quote, code block, divider, table, and heading levels.
  const inTag = (tag) => { const e = $("dx-ta"); let n = getSelection().anchorNode; while (n && n !== e) { if (n.tagName === tag) return n; n = n.parentNode; } return null; };
  const inLi = () => inTag("LI");
  const inCell = () => inTag("TD") || inTag("TH");
  const emptyCell = (tag) => { const c = document.createElement(tag); c.appendChild(document.createElement("br")); return c; };
  const caretIn = (el, atEnd) => { const r = document.createRange(); r.selectNodeContents(el); r.collapse(!atEnd); const sl = getSelection(); sl.removeAllRanges(); sl.addRange(r); };
  const freshP = () => { const p = document.createElement("p"); p.appendChild(document.createElement("br")); return p; };
  function richBlock(kind, e) {
    if (kind === "strike") { editing.okStrike = true; try { document.execCommand("strikeThrough"); } finally { editing.okStrike = false; } return true; }
    if (/^h[0-3]$/.test(kind)) {
      const blk = blockOf(e); if (!blk || inLi()) return true;
      const n = +kind[1]; if (!/^(P|DIV|H[1-6])$/.test(blk.tagName)) return true;
      const at = caret(); retag(blk, n ? "h" + n : "p"); putCaret(at); return true;
    }
    if (kind === "checklist") {
      let li = inLi();
      if (!li) { richFmt("list", e); li = inLi(); if (!li) return true; }
      if (li.parentNode.tagName === "OL") { const at = caret(); retag(li.parentNode, "ul"); putCaret(at); li = inLi() || li; }
      if (li.dataset.tk != null) { delete li.dataset.tk; li.classList.remove("tk"); } else { li.dataset.tk = "0"; li.classList.add("tk"); }
      return true;
    }
    if (kind === "quote") {
      if (inLi()) return true;
      const q = inTag("BLOCKQUOTE");
      if (q) { const at = caret(); const f = document.createDocumentFragment(); for (const c of Array.from(q.childNodes)) f.appendChild(c); q.replaceWith(f); putCaret(at); return true; }
      const blk = blockOf(e); if (!blk || !/^(P|DIV|H[1-6])$/.test(blk.tagName)) return true;
      const at = caret(), bq = document.createElement("blockquote"), p = document.createElement("p");
      while (blk.firstChild) p.appendChild(blk.firstChild); if (!p.firstChild) p.appendChild(document.createElement("br"));
      bq.appendChild(p); blk.replaceWith(bq); putCaret(at); if (caret() < 0) caretIn(p, true); return true;
    }
    if (kind === "codeblock") {
      const pre = inTag("PRE");
      if (pre) { const p = document.createElement("p"); p.textContent = pre.textContent.replace(/\n$/, "") || ""; if (!p.firstChild) p.appendChild(document.createElement("br")); pre.replaceWith(p); caretIn(p, true); return true; }
      if (inLi()) return true;
      const blk = blockOf(e); if (!blk || !/^(P|DIV|H[1-6])$/.test(blk.tagName)) return true;
      const el = document.createElement("pre"); el.textContent = preText(blk).replace(/\n$/, ""); if (!el.firstChild) el.appendChild(document.createElement("br"));
      blk.replaceWith(el); caretIn(el, true); return true;
    }
    if (kind === "hr" || kind === "table") {
      if (inLi() || inTag("PRE")) return true;
      const blk = blockOf(e); if (!blk) return true;
      let el;
      if (kind === "hr") el = document.createElement("hr");
      else {
        el = document.createElement("table"); const tb = document.createElement("tbody"); el.appendChild(tb);
        for (let r = 0; r < 3; r++) { const tr = document.createElement("tr"); for (let c = 0; c < 3; c++) tr.appendChild(emptyCell(r ? "td" : "th")); tb.appendChild(tr); }
      }
      const blank = !blk.textContent.trim() && /^(P|DIV)$/.test(blk.tagName);
      if (blank) blk.replaceWith(el); else blk.after(el);
      if (!el.nextElementSibling) el.after(freshP());
      if (kind === "table") caretIn(el.querySelector("th"), false); else caretIn(el.nextElementSibling, false);
      return true;
    }
    if (/^(addRow|addCol|delRow|delCol|delTable)$/.test(kind)) {
      const cell = inCell(), tb = cell && cell.closest("table"); if (!tb) return true;
      const tr = cell.parentNode, rows = Array.from(tb.querySelectorAll("tr")), ci = Array.from(tr.children).indexOf(cell), ri = rows.indexOf(tr);
      if (kind === "addRow") { const n = document.createElement("tr"); Array.from(tr.children).forEach(() => n.appendChild(emptyCell("td"))); tr.after(n); caretIn(n.children[ci], false); }
      else if (kind === "addCol") { rows.forEach((r) => { const c = emptyCell(r === rows[0] ? "th" : "td"); r.children[ci].after(c); }); caretIn(tr.children[ci + 1], false); }
      else if (kind === "delRow") { if (rows.length <= 1) { tb.remove(); return true; } const to = rows[ri + 1] || rows[ri - 1]; tr.remove(); if (ri === 0) Array.from(to.children).forEach((c) => { if (c.tagName === "TD") { const h = document.createElement("th"); while (c.firstChild) h.appendChild(c.firstChild); c.replaceWith(h); } }); caretIn(to.children[Math.min(ci, to.children.length - 1)], false); }
      else if (kind === "delCol") { if (tr.children.length <= 1) { tb.closest("table").remove(); return true; } rows.forEach((r) => r.children[ci].remove()); caretIn(tr.children[Math.min(ci, tr.children.length - 1)], false); }
      else if (kind === "delTable") { const nx = tb.nextElementSibling || tb.previousElementSibling; tb.remove(); if (nx) caretIn(nx, false); }
      const top = $("dx-ta"); if (!top.querySelector("*")) top.appendChild(freshP());
      return true;
    }
    return false;
  }
  // Tab moves between table cells; the last cell adds a row. Enter in a checklist item starts an unticked one.
  function wireBlocks(e) {
    e.addEventListener("keydown", (ev) => {
      if (ev.key === "Tab" && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
        const c = inCell(); if (!c) return; ev.preventDefault();
        const cells = Array.from(c.closest("table").querySelectorAll("th, td")), i = cells.indexOf(c) + (ev.shiftKey ? -1 : 1);
        if (i >= cells.length) { richBlock("addRow", e); e.dispatchEvent(new Event("input", { bubbles: true })); return; }
        if (i >= 0) caretIn(cells[i], false);
      } else if (ev.key === "Escape" && document.body.classList.contains("dx-focus")) { ev.preventDefault(); focusMode(false); }
    });
    e.addEventListener("beforeinput", (ev) => {
      if (ev.inputType !== "insertParagraph") return;
      const li = inLi(); if (!li || li.dataset.tk == null) return;
      queueMicrotask(() => { const n = inLi(); if (n && n.dataset.tk != null) { n.dataset.tk = "0"; } });
    });
    e.addEventListener("click", (ev) => { // a tap on the box in front of a checklist item ticks it
      const li = ev.target.closest?.("li.tk"); if (!li || !e.contains(li) || ev.target !== li) return;
      const r = li.getBoundingClientRect(); if (ev.clientX - r.left > 28) return;
      li.dataset.tk = li.dataset.tk === "1" ? "0" : "1"; e.dispatchEvent(new Event("input", { bubbles: true })); snap();
    });
  }
  // Outline: the headings of the Doc, a tap jumps there.
  function paintOutline() {
    const root = $("dx-ta") || $("rv-doc"); let o = $("dx-outline");
    if (!o) return;
    const hs = Array.from(root.querySelectorAll("h1, h2, h3, h4, h5, h6"));
    o.innerHTML = hs.length ? hs.map((h, i) => `<button type="button" class="dx-ol dx-ol${h.tagName[1]}" data-dx="goto" data-i="${i}">${esc(h.textContent.trim() || "…")}</button>`).join("") : `<div class="dx-note">${esc(T.noHeads)}</div>`;
  }
  function toggleOutline(on) {
    let o = $("dx-outline"); const btns = document.querySelectorAll("[data-dx=outline]");
    if (on === undefined) on = !o;
    if (!on) { o?.remove(); btns.forEach((b) => { b.setAttribute("aria-pressed", "false"); b.classList.remove("on"); }); return; }
    if (!o) { o = document.createElement("nav"); o.id = "dx-outline"; o.className = "dx-outline"; o.setAttribute("aria-label", T.outline); $("dx-tools").insertAdjacentElement("afterend", o); }
    btns.forEach((b) => { b.setAttribute("aria-pressed", "true"); b.classList.add("on"); }); paintOutline();
  }
  function gotoHeading(i) {
    const root = $("dx-ta") || $("rv-doc"), h = root.querySelectorAll("h1, h2, h3, h4, h5, h6")[i]; if (!h) return;
    h.scrollIntoView({ block: "start", behavior: "auto" });
    if ($("dx-ta") && editing?.rich) { $("dx-ta").focus({ preventScroll: true }); caretIn(h, true); }
  }
  // Focus mode: the Doc alone on the whole screen. Esc or the same button leaves it.
  function focusMode(on) {
    const stage = $("rv-doc")?.parentElement; if (!stage) return;
    if (on === undefined) on = !document.body.classList.contains("dx-focus");
    document.body.classList.toggle("dx-focus", !!on); stage.classList.toggle("dx-stage", !!on);
    if (!on) document.querySelectorAll(".dx-stage").forEach((x) => x.classList.remove("dx-stage"));
  }
  function printDoc() {
    const md = editing ? val() : cur?.text || ""; if (!cur) return;
    const f = document.createElement("iframe"); f.style.cssText = "position:fixed;right:0;bottom:0;width:0;height:0;border:0";
    document.body.appendChild(f);
    const d = f.contentDocument; d.open();
    d.write(`<!doctype html><meta charset="utf-8"><title>${esc(cur.title || "")}</title><style>body{font:12pt/1.55 Georgia,serif;color:#111;max-width:42em;margin:2em auto}h1,h2,h3{font-family:system-ui,sans-serif}table{border-collapse:collapse}td,th{border:1px solid #999;padding:.3em .6em}pre{background:#f2f2f2;padding:.6em;white-space:pre-wrap}blockquote{border-left:3px solid #999;margin-left:0;padding-left:1em;color:#444}li.tk{list-style:none}li.tk::before{content:"\\2610 ";margin-left:-1.4em}li.tk[data-tk="1"]::before{content:"\\2611 "}</style><body>${MB.md(md)}</body>`);
    d.close();
    setTimeout(() => { try { f.contentWindow.focus(); f.contentWindow.print(); } catch {} setTimeout(() => f.remove(), 2000); }, 200);
  }
  function headingMenu(btn) {
    const keep = getSelection().rangeCount ? getSelection().getRangeAt(0).cloneRange() : null;
    const go = (k) => () => { const e = $("dx-ta"); if (!e) return; e.focus({ preventScroll: true }); if (keep && editing?.rich) { const sl = getSelection(); sl.removeAllRanges(); sl.addRange(keep); } if (editing?.rich) { richBlock(k, e); e.dispatchEvent(new Event("input", { bubbles: true })); snap(); pressed(); } else fmt(k); };
    MB.menu(btn, [{ label: T.para, onClick: go("h0") }, { label: T.h1, onClick: go("h1") }, { label: T.h2, onClick: go("h2") }, { label: T.h3, onClick: go("h3") }], { label: T.heading });
  }
  function moreMenu(btn) {
    const keep = getSelection().rangeCount ? getSelection().getRangeAt(0).cloneRange() : null;
    const act = (k) => () => { const e = $("dx-ta"); if (!e) return; e.focus({ preventScroll: true }); if (keep && editing?.rich) { const sl = getSelection(); sl.removeAllRanges(); sl.addRange(keep); } if (editing?.rich) { if (richBlock(k, e)) { e.dispatchEvent(new Event("input", { bubbles: true })); snap(); pressed(); } } else fmt(k); };
    const inT = editing?.rich && !!(keep && (() => { let n = keep.startContainer; const e = $("dx-ta"); while (n && n !== e) { if (n.tagName === "TD" || n.tagName === "TH") return true; n = n.parentNode; } return false; })());
    const items = [{ label: T.olist, onClick: act("olist") }, { label: T.codeblock, onClick: act("codeblock") }, { label: T.divider, onClick: act("hr") }, { label: T.table, onClick: act("table") }];
    if (inT) items.push("-", { label: T.addRow, onClick: act("addRow") }, { label: T.addCol, onClick: act("addCol") }, { label: T.delRow, onClick: act("delRow") }, { label: T.delCol, onClick: act("delCol") }, { label: T.delTable, danger: true, onClick: act("delTable") });
    items.push("-", { label: document.body.classList.contains("dx-focus") ? T.leaveFocus : T.focus, onClick: () => focusMode() }, { label: T.print, onClick: printDoc }, { label: MB.exportLabel?.() || T.download, onClick: () => download(btn) }, { label: editing?.rich ? T.showMd : T.showFmt, onClick: () => switchMode() });
    MB.menu(btn, items, { label: T.more });
  }
  function openLinkRow() {
    if ($("dx-link")) { $("dx-link").remove(); return; }
    const sel = getSelection(); savedRange = sel.rangeCount ? sel.getRangeAt(0).cloneRange() : null;
    const row = document.createElement("form"); row.id = "dx-link"; row.className = "dx-link"; row.noValidate = true;
    row.innerHTML = `<input type="text" inputmode="url" autocapitalize="off" autocomplete="off" class="k-field" id="dx-url" placeholder="https://" aria-label="${esc(T.linkPh)}"><button type="submit" class="k-btn">${esc(T.linkAdd)}</button>`;
    row.addEventListener("submit", (ev) => {
      ev.preventDefault();
      let url = $("dx-url").value.trim(); if (!url) return;
      if (!/^[a-z][a-z0-9+.-]*:/i.test(url)) url = "https://" + url;
      if (!/^https?:\/\//i.test(url)) { status(T.linkWeb); return; }
      url = url.replace(/^https?:\/\//i, (m0) => m0.toLowerCase()).replace(/\s/g, "%20").replace(/\(/g, "%28").replace(/\)/g, "%29");
      const e = $("dx-ta"); e.focus({ preventScroll: true });
      if (savedRange) { const s = getSelection(); s.removeAllRanges(); s.addRange(savedRange); }
      if (getSelection().isCollapsed) document.execCommand("insertHTML", false, `<a href="${esc(url)}">${esc(url)}</a>`); else document.execCommand("createLink", false, url);
      row.remove(); e.dispatchEvent(new Event("input", { bubbles: true })); snap();
    });
    $("dx-tools").appendChild(row); $("dx-url").focus();
  }

  // The server never refuses typing. If the Bot changed the Doc meanwhile it carries the change into your text and says so.
  async function save(final) {
    const ed = editing; if (!ed) return true;
    clearTimeout(ed.timer);
    if (ed.busy) { ed.again = true; return true; } // one save at a time, so its base is never stale against our own save
    const ta = $("dx-ta"); if (!ta || !ed.dirty) return true;
    ed.busy = true;
    const sent = val();
    try {
      const r = await MB.api("POST", `/api/artifacts/${ed.id}/doc/save`, { text: sent, base: ed.base, session: ed.session });
      if (editing !== ed) { if (stashed(ed.id)?.text === sent) stash(ed.id, null); else flush(); return true; } // left the Doc meanwhile: the kept words are sent from there
      cur.text = r.text; cur.version = r.version; if (r.marks) cur.marks = r.marks; if (r.merged) ed.exact = true;
      if (val() === sent) { ed.base = r.version; ed.dirty = false; stash(ed.id, null); if (r.text !== sent) { if (ed.rich && !holds(r.text, ed.exact || cur.marks?.length > 0)) { const at = mdCaret(sent); mountEditor(r.text, false, T.plainOnly); putCaret(mdMap(sent, r.text, at)); } else { setVal(r.text); ed.hist = [val()]; ed.hi = 0; } } }
      else { if (!r.merged) ed.base = r.version; ed.dirty = true; ed.timer = setTimeout(save, 600); } // typed meanwhile: a merged text is not in the box yet, so the base stays and the next save merges again
      status(r.merged && !ed.fromKept ? fill(T.merged, { bot: botName(cur.botId) }) + (r.skipped ? " " + fill(T.skipped, { n: r.skipped }) : "") : r.skipped ? fill(T.skipped, { n: r.skipped }) : T.saved); ed.fromKept = false;
      return true;
    } catch { if (editing !== ed) return false; status(T.notSaved); ed.timer = setTimeout(save, 4000); return false; }
    finally { ed.busy = false; if (ed.again) { ed.again = false; if (editing === ed && ed.dirty) ed.timer = setTimeout(save, 200); } }
  }
  // Download: Word and PDF come first. Words typed and not yet saved are saved first, so the file is the latest version.
  async function download(btn) {
    if (!cur) return;
    if (editing) {
      clearTimeout(editing.timer);
      while (editing?.busy) await new Promise((r) => setTimeout(r, 50));
      for (let i = 0; i < 4 && editing?.dirty; i++) { if (!(await save(true))) return; while (editing?.busy) await new Promise((r) => setTimeout(r, 50)); }
      if (editing?.dirty) return;
    }
    MB.docDownload?.(btn, cur.id, cur.version);
  }
  // A new empty Doc, opened straight in Edit. botId: whose Doc (the main Bot when left out).
  let autoEdit = 0;
  async function newDoc(botId) {
    let r;
    try { r = await MB.api("POST", "/api/artifacts/new-doc", botId ? { botId } : {}); } catch (e) { MB.toast?.((e && e.message) || T.cantNew, { kind: "error" }); return; }
    autoEdit = r.id;
    MB.review?.reload?.();
    MB.review.open(r.id, null, "library");
  }
  MB.docs.newDoc = newDoc; MB.newDoc = newDoc;
  MB.docs.writeMe = async () => { const b = MB.bots?.().find((x) => x.primary) || MB.bots?.()[0]; if (b) await MB.draftTo(b.id, MB.t(T.writeMe)); };
  async function finishEdit() {
    if (!editing) return;
    while (editing?.busy) await new Promise((r) => setTimeout(r, 100)); // a save is running: wait, then send what was typed since
    for (let i = 0; i < 4 && editing?.dirty; i++) { if (!(await save(true))) return; while (editing?.busy) await new Promise((r) => setTimeout(r, 50)); }
    if (!editing || editing.dirty) return;
    editing = null; freeDoc(); focusMode(false);
    const art = $("rv-doc"); // draw the page again ourselves, so it also leaves the editor when nothing changed
    if (art && cur) { delete art.dataset.dx; art.innerHTML = page(cur.text); sync(cur.key); }
    redraw();
  }

  // ---- Change this: the request box under the Doc --------------------------------------------
  function paintAsk() {
    $("dx-ask")?.remove();
    if (!cur) return;
    const host = document.createElement("div"); host.id = "dx-ask"; host.className = "dx-ask"; host.dataset.quoteComposer = `${SCOPE}${cur.id}`;
    host.innerHTML = `<div class="dx-wait" id="dx-wait" hidden></div><div class="dx-row"><textarea id="dx-in" class="k-field" data-mic rows="3" maxlength="2000" placeholder="${esc(T.ph)}" aria-label="${esc(T.ph)}"></textarea><button type="button" class="k-btn primary" data-dx="send">${esc(T.send)}</button></div>`;
    ($("rv-stage") || $("rv-doc").parentElement).appendChild(host);
    paintWait();
  }
  function paintWait() {
    const w = $("dx-wait"); if (!w) return;
    w.hidden = !wait;
    if (wait) w.innerHTML = `<span>${esc(fill(T.working, { bot: botName(wait.botId) }))}</span><button type="button" class="k-btn" data-dx="stop">${esc(T.stop)}</button>`;
  }
  function stopWait() { if (wait) clearTimeout(wait.timer); wait = null; paintWait(); }
  let sending = false;
  async function send() {
    if (sending) return;
    sending = true;
    try { await send1(); } finally { sending = false; }
  }
  async function send1() {
    const scope = `${SCOPE}${cur.id}`, ta = $("dx-in"), text = ta.value.trim();
    const q = MB.quote?.peek(scope); // words selected: only that part changes; none: the Bot works on the whole Doc
    if (!text) { ta.focus(); return; }
    try {
      await MB.api("POST", `/api/artifacts/${cur.id}/doc/change`, { quote: q?.items?.[0]?.text || "", instruction: text });
      if (q?.items?.length) MB.quote.take(scope);
      ta.value = ""; $("dx-ask")?.classList.remove("open");
      wait = { id: cur.id, botId: cur.botId, since: cur.version, seen: !!MB.bot?.(cur.botId)?.working, timer: setTimeout(stopWait, 180000) };
      paintWait();
    } catch (e) { MB.toast(e?.message || T.failed, { kind: "error" }); }
  }

  document.addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-dx]"); if (!b) return;
    const k = b.dataset.dx, i = b.dataset.i == null ? null : +b.dataset.i;
    if (k === "edit") startEdit(); else if (k === "keptkeep") { const p = stashed(cur?.id); if (p) startEdit(p); } else if (k === "keptdrop") { if (cur) stash(cur.id, null); $("dx-kept")?.remove(); } else if (k === "done") finishEdit(); else if (k === "dl") download(b); else if (k === "fmt") { if (b.dataset.f === "heading") headingMenu(b); else fmt(b.dataset.f); } else if (k === "outline") toggleOutline(); else if (k === "more") moreMenu(b); else if (k === "goto") gotoHeading(i); else if (k === "mode") switchMode(); else if (k === "undo") histGo(-1); else if (k === "redo") histGo(1); else if (k === "find") (finder?.isOpen() ? finder.close() : finder?.open());
    else if (k === "keep") act("keep", i); else if (k === "putback") act("putback", i);
    else if (k === "ask") { const h = $("dx-ask"); if (h) { h.classList.toggle("open"); if (h.classList.contains("open")) $("dx-in")?.focus(); } } else if (k === "send") send(); else if (k === "stop") stopWait();
    else if (k === "toggle") { const l = $("dx-list"), o = l.hidden; l.hidden = !o; listOpen = o; b.textContent = o ? T.hide : T.show; b.setAttribute("aria-expanded", String(o)); }
  });
  document.addEventListener("mousedown", (e) => { if (editing && e.target.closest?.("#dx-tools .ed-bar [data-dx]:not([data-dx=find]):not([data-dx=done]):not([data-dx=dl])")) e.preventDefault(); }); // a tap on a button keeps the caret (and the keyboard) where they are
  // Offline and leaving: kept words are sent when the network is back or the Doc opens again; closing with unsaved words asks first.
  window.addEventListener("online", () => { if (editing?.dirty) save(); else flush(); });
  window.addEventListener("beforeunload", (e) => { if (editing?.dirty) { e.preventDefault(); e.returnValue = ""; } });
  window.addEventListener("hashchange", () => { focusMode(false); if (editing) { keepNow(); const f = freeDoc(); editing = null; f.then(flush); return; } flush(); });
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden" && editing) keepNow(); });
  window.addEventListener("pagehide", () => { if (editing) keepNow(); }); // the words are already kept; the box is gone, so send them
  // A second screen: when this one comes back into view, a newer version of the open Doc is drawn (once, not for both events).
  let freshAt = 0;
  async function freshen() {
    if (document.visibilityState === "hidden" || editing || !cur || !$("rv-doc") || Date.now() - freshAt < 1500) return;
    freshAt = Date.now();
    try { const s = await MB.api("GET", `/api/artifacts/${cur.id}/doc`); if (s.version > cur.version) { MB.toast(T.updated); redraw(); } } catch {}
  }
  document.addEventListener("visibilitychange", freshen);
  window.addEventListener("focus", freshen);
  flush();
})();
