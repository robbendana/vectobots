// MegaBots feature: attach files in a group chat, a Huddle or a Sprint. The file is kept for that conversation as soon as you pick it
// (POST /api/{groups,huddles,rooms}/{id}/files) and shows as a small chip above the box. It goes out with your next message, which names
// it in `files`. The 1:1 chat has its own paperclip in files.js. Used by groups.js, huddles.js and rooms.js through MB.attach.
(() => {
  "use strict";
  const { esc } = MB;
  const MAX_BYTES = 500 * 1024 * 1024; // any kind of file
  const MAX_FILES = 10;
  const state = new Map(); // "kind:id" -> { files: [{ id, name, size }], busy: number }
  const keyOf = (kind, id) => `${kind}:${id}`;
  const st = (kind, id) => { const k = keyOf(kind, id); if (!state.has(k)) state.set(k, { files: [], busy: 0 }); return state.get(k); };
  const CLIP = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M19 11.5l-7 7a4.5 4.5 0 0 1-6.4-6.4l7.5-7.5a3 3 0 0 1 4.3 4.3l-7.5 7.5a1.5 1.5 0 0 1-2.2-2.2l6.8-6.8"/></svg>';
  const X = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 7l10 10M17 7L7 17"/></svg>';
  const WORDS = { groups: "group chat", huddles: "Huddle", rooms: "Sprint" };

  const chipsInner = (s) => s.files.map((f, i) => `<span class="att-chip" title="${esc(f.name)}"><span class="att-name">${esc(f.name)}</span><button type="button" class="att-x" data-att-rm="${i}" aria-label="Remove ${esc(f.name)}">${X}</button></span>`).join("")
    + (s.busy ? `<span class="att-chip att-busy" role="status"><span class="att-name">Uploading…</span></span>` : "");

  // The chips row. Always in the page (hidden while empty) so a new file can appear without drawing the box again.
  function chips(kind, id) {
    const s = st(kind, id);
    const empty = !s.files.length && !s.busy;
    return `<div class="att-chips" data-att-chips data-att-kind="${esc(kind)}" data-att-id="${esc(id)}"${empty ? " hidden" : ""}>${chipsInner(s)}</div>`;
  }
  const button = (kind, id, cls = "") => `<button type="button" class="icon-btn att-add ${cls}" data-att-add data-att-kind="${esc(kind)}" data-att-id="${esc(id)}" title="Attach a file" aria-label="Attach a file to this ${WORDS[kind] || "chat"}" data-fk="attach">${CLIP}</button>`;

  function refresh(kind, id) {
    const s = st(kind, id);
    document.querySelectorAll("[data-att-chips]").forEach((el) => {
      if (el.dataset.attKind !== kind || el.dataset.attId !== id) return;
      el.hidden = !s.files.length && !s.busy;
      el.innerHTML = chipsInner(s);
    });
    later();
  }

  async function uploadOne(kind, id, file) {
    const res = await fetch(`/api/${kind}/${encodeURIComponent(id)}/files`, {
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

  async function add(kind, id, list) {
    const s = st(kind, id);
    let files = [...list];
    if (!files.length) return;
    const room = MAX_FILES - s.files.length - s.busy;
    if (room <= 0) return void MB.toast(`Only ${MAX_FILES} files go with one message.`);
    if (files.length > room) { MB.toast(`Only ${MAX_FILES} files go with one message, so the rest were skipped.`); files = files.slice(0, room); }
    files = files.filter((f) => {
      if (f.size > MAX_BYTES) { MB.toast(`${f.name} is over 500 MB, so it was skipped.`); return false; }
      if (f.size === 0) { MB.toast(`${f.name} is empty, so it was skipped.`); return false; }
      return true;
    });
    s.busy += files.length; refresh(kind, id); // every file waiting counts toward the limit at once
    for (const f of files) {
      try {
        const r = await uploadOne(kind, id, f);
        s.files.push({ id: r.id, name: r.name || f.name, size: r.size || f.size });
        MB.bigFileNotice?.(r, f);
      } catch (e) { MB.toast(`Couldn't attach ${f.name}. ${MB.plain ? MB.plain(e.message) : e.message}`, { kind: "error" }); }
      s.busy--; refresh(kind, id);
    }
  }

  function pick(kind, id) {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    input.hidden = true;
    input.setAttribute("data-att-input", "");
    document.body.appendChild(input);
    input.addEventListener("change", () => { add(kind, id, input.files).finally(() => input.remove()); });
    input.addEventListener("cancel", () => input.remove());
    input.click();
  }

  document.addEventListener("click", (e) => {
    const a = e.target.closest("[data-att-add]");
    if (a) { e.preventDefault(); return void pick(a.dataset.attKind, a.dataset.attId); }
    const x = e.target.closest("[data-att-rm]");
    if (!x) return;
    const c = x.closest("[data-att-chips]");
    const s = st(c.dataset.attKind, c.dataset.attId);
    const [f] = s.files.splice(+x.dataset.attRm, 1);
    refresh(c.dataset.attKind, c.dataset.attId);
    if (f) fetch(`/api/files/${f.id}`, { method: "DELETE" }).catch(() => {}); // an unsent file goes to the Trash, not the Library
  });

  // The one message box for a group chat, a Huddle and a Sprint: the same markup as the 1:1 chat box (.composer), so the same
  // look, sizes and phone layout. o: kind (attach scope), id, form (extra form attributes), textarea (id, attrs, placeholder, max),
  // foot (extra buttons at the left of the foot), mic (id), send (attrs). Returns the chips row and the form.
  const composer = (o) => `${chips(o.kind, o.id)}<form class="composer ${o.cls || ""}" data-att-form data-att-kind="${esc(o.kind)}" data-att-id="${esc(o.id)}"${o.paste ? " data-att-paste" : ""} ${o.form || ""} novalidate>
      <textarea id="${esc(o.textId)}" rows="1" maxlength="${+o.max || 2000}" placeholder="${esc(o.placeholder)}" aria-label="${esc(o.placeholder)}" ${o.textAttrs || ""}></textarea>
      <div class="composer-foot">${button(o.kind, o.id, "composer-plus")}${o.foot || ""}<span class="spacer"></span>
        <button type="button" class="icon-btn composer-mic" id="${esc(o.micId)}" title="Voice typing" aria-label="Voice typing" data-fk="mic">${MIC}</button>
        <button type="submit" class="send" ${o.sendId ? `id="${esc(o.sendId)}"` : ""} aria-label="Send" title="Send" ${o.send || 'data-fk="send"'}>${UP}</button>
      </div></form>`;
  const MIC = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/></svg>';
  const UP = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 19V5M6 11l6-6 6 6"/></svg>';

  // ---- Files in messages: "[Attached, in your working folder: "path" (5 B); ...] text" shows as file cards, like the 1:1 chat ----
  const ATT = /^\[Attached, in your working folder: ((?:"[^"]+" \([^)]*\)(?:; )?)+)\] ?/;
  const known = new Map(); // lead Bot id -> [file], loaded once, refreshed when the server says files changed
  const asked = new Set();
  function loadFiles(lead) {
    if (!lead || asked.has(lead)) return;
    asked.add(lead);
    MB.api("GET", `/api/files?bot=${encodeURIComponent(lead)}`).then((l) => { known.set(lead, l || []); later(); }).catch(() => {});
  }
  MB.on?.("files", (e) => { if (e.botId && known.has(e.botId)) { asked.delete(e.botId); loadFiles(e.botId); } });
  // render(text, lead): { cards, text }: the cards' html (empty when the message has no files) and the text without the leading line.
  function render(text, lead) {
    const m = ATT.exec(text || "");
    if (!m) return { cards: "", text };
    loadFiles(lead);
    const items = [...m[1].matchAll(/"([^"]+)" \(([^)]*)\)/g)].map((x) => ({ path: x[1], size: x[2], name: x[1].split("/").pop().replace(/^\d{4}-\d{2}-\d{2}-(?:\d+-)?/, "") }));
    const cards = items.map((f) => `<span class="att-card" data-att-path="${esc(f.path)}" data-att-lead="${esc(lead || "")}"><span class="att-name">${esc(f.name)}</span><span class="att-size">${esc(f.size)}</span></span>`).join("");
    return { cards: `<div class="att-cards">${cards}</div>`, text: text.slice(m[0].length) };
  }
  // plain(text): the message as one line without the attached-files line (a list row, a collapsed question): your words, or "Sent a file".
  function plain(text) {
    const m = ATT.exec(text || "");
    if (!m) return text;
    const rest = text.slice(m[0].length).trim();
    const n = (m[1].match(/"[^"]+" \(/g) || []).length;
    return rest && rest !== "Please look at what I attached." ? rest : (n === 1 ? "Sent a file" : `Sent ${n} files`);
  }
  // Plain cards become the Library's own file chip (a thumbnail, Open or Download) once the lead's files are known.
  function hydrate() {
    document.querySelectorAll(".att-card[data-att-path]").forEach((el) => {
      const f = (known.get(el.dataset.attLead) || []).find((x) => x.path === el.dataset.attPath);
      if (f && MB.fileChip) el.outerHTML = MB.fileChip(f);
    });
  }

  // Send is lit when there is something to send (text or a file), like the 1:1 box; the paperclip and Send follow the box when it is off.
  let queued = false;
  function sync() {
    queued = false;
    document.querySelectorAll("form[data-att-form]").forEach((f) => {
      const ta = f.querySelector("textarea"), send = f.querySelector(".send"), clip = f.querySelector("[data-att-add]");
      if (!ta || !send) return;
      const s = st(f.dataset.attKind, f.dataset.attId);
      send.classList.toggle("ready", !!ta.value.trim() || s.files.length > 0);
      if (clip) clip.disabled = !!ta.disabled;
    });
    hydrate();
  }
  const later = () => { if (!queued) { queued = true; requestAnimationFrame(sync); } };
  document.addEventListener("input", (e) => { if (e.target.closest?.("form[data-att-form]")) later(); });
  new MutationObserver(later).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["disabled", "hidden"] });

  // A long paste is never cut or lost: where the box asks for it (VectoCode chat), text of 1000 characters or more (or 25 lines)
  // becomes a text file that goes with the message, so the Bots read all of it. A short paste lands in the box as usual.
  const PASTE_CHARS = 1000, PASTE_LINES = 25;
  document.addEventListener("paste", (e) => {
    const ta = e.target;
    const form = ta?.closest?.("form[data-att-paste]");
    if (!form || ta.tagName !== "TEXTAREA") return;
    const text = e.clipboardData?.getData("text/plain") || "";
    if (text.length < PASTE_CHARS && text.split("\n").length < PASTE_LINES) return;
    e.preventDefault();
    const d = new Date(), p2 = (n) => String(n).padStart(2, "0");
    const name = `pasted-${d.getFullYear()}${p2(d.getMonth() + 1)}${p2(d.getDate())}-${p2(d.getHours())}${p2(d.getMinutes())}${p2(d.getSeconds())}.txt`;
    add(form.dataset.attKind, form.dataset.attId, [new File([text], name, { type: "text/plain" })]);
  });

  // Drag a file onto a chat to attach it: it goes to the box on that page.
  const dropForm = (e) => (e.dataTransfer?.types?.includes("Files") ? document.querySelector("form[data-att-form]") : null);
  document.addEventListener("dragover", (e) => { const f = dropForm(e); if (!f || !f.closest(".sheet, .hd-page, .rm-chat, .gc-page, .view-body")) return; e.preventDefault(); f.closest(".composer-wrap")?.classList.add("mbf-drop"); });
  document.addEventListener("dragleave", (e) => { if (!e.relatedTarget) document.querySelectorAll(".composer-wrap.mbf-drop").forEach((x) => x.classList.remove("mbf-drop")); });
  document.addEventListener("drop", (e) => {
    const f = dropForm(e);
    document.querySelectorAll(".composer-wrap.mbf-drop").forEach((x) => x.classList.remove("mbf-drop"));
    if (!f || !e.dataTransfer.files.length) return;
    e.preventDefault();
    add(f.dataset.attKind, f.dataset.attId, e.dataTransfer.files);
  });

  MB.attach = {
    composer, render, plain,
    button, chips,
    ids: (kind, id) => st(kind, id).files.map((f) => f.id),
    count: (kind, id) => st(kind, id).files.length,
    // True while a file is still uploading; tells the person to wait (so Send never does nothing without a word).
    busy: (kind, id) => { const b = st(kind, id).busy > 0; if (b) MB.toast("Wait for the file to finish uploading."); return b; },
    // Called after the message went out: the chips are gone.
    clear: (kind, id) => { st(kind, id).files = []; refresh(kind, id); },
  };
})();
