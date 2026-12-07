// VectoBots feature: Notes. A read-only view of the notes the Bots keep (Markdown, in the server's vault folder),
// plus "Download notes" (a zip you can open in Obsidian). You write nothing here; the Bots do.
(() => {
  const st = { notes: null, open: null, text: null, error: null, loading: false, page: null, sugg: null, undo: null, sel: new Set(), busy: false, archived: null, imp: { file: null, look: null, result: null, busy: false, bots: false, error: null, history: null } };
  const CHEV = `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>`;
  // The folders you opened stay open when the list is drawn again (a Bot wrote a note meanwhile).
  const opened = new Set();
  let touched = false;
  let root = null;
  let pending = null; // a note to open as soon as the page is drawn (from Today or the Memory page)
  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      suggest1: "{n} note looks unused",
      suggestN: "{n} notes look unused",
      suggestSub1: "No Bot has used it for months. You choose what moves to the Archive. Nothing is deleted.",
      suggestSubN: "No Bot has used them for months. You choose what moves to the Archive. Nothing is deleted.",
      review: "Review",
      importNotion: "Import from Notion",
      archive: "Archive",
      note1: "{n} note",
      noteN: "{n} notes",
      already1: "{n} page was already there and left alone",
      alreadyN: "{n} pages were already there and left alone",
      renamed1: "{n} page got a new name (2) because a note with that name exists",
      renamedN: "{n} pages got a new name (2) because a note with that name exists",
      other1: "{n} other file was skipped (tables and attachments)",
      otherN: "{n} other files were skipped (tables and attachments)",
      noRoom1: "{n} page did not fit: the notes are full",
      noRoomN: "{n} pages did not fit: the notes are full",
      unread1: "{n} page could not be read",
      unreadN: "{n} pages could not be read",
      held1: "{n} page was held back because it looks like it holds a password, key or card number: {names}.",
      heldN: "{n} pages were held back because they look like they hold a password, key or card number: {names}.",
      topLevel: "Top level",
      pages: "pages",
      folders: "folders",
      imagesSkipped: "images skipped",
      importing: "Importing. Big exports take a minute.",
      looking: "Looking inside the file...",
      imported: "Imported",
      inFolder: "They are in the folder {root}. Nothing you already had was changed.",
      seeNotes: "See the notes",
      importAnother: "Import another",
      foundIn: "Found in {name}",
      nothingNew: "There is nothing new to import: every page is already in your notes.",
      letBots: "Let my Bots use these notes",
      honest: "Off: your Bots are not shown these notes. A Bot that goes looking through your files could still find them.",
      importN: "Import {notes}",
      cancel: "Cancel",
      howExport: "In Notion open Settings, choose Export all workspace content, pick Markdown & CSV, and download the file. Then choose it here. You do not sign in to Notion and no key is needed. The file stays on your server.",
      chooseFile: "Choose the Notion file",
      kept: "Titles and folders are kept. Pictures are not imported. Nothing is overwritten: a note that exists keeps its place.",
      backNotes: "Back to the notes",
      earlier: "Earlier imports",
      importNum: "Import {n}",
      idleMonths: "Not used for {n} months",
      idleDays: "Not used for {n} days",
      suggestedFor: "Suggested for the Archive",
      pickToMove: "Notes no Bot has used for a long time. Pick the ones to move. Moved notes stay readable, are not deleted, and you can restore them below.",
      moveTo: "Move {n}to the Archive",
      keepThem: "Keep them where they are",
      selectNone: "Select none",
      selectAll: "Select all",
      nothingSuggest: "Nothing to suggest",
      nothingSuggestSub: "Notes that nobody uses for three months show up here. You decide what moves.",
      inArchive: "In the Archive",
      loading: "Loading...",
      restore: "Restore",
      archiveEmpty: "The Archive is empty",
      archiveEmptySub: "Notes you move here are kept and can be restored any time.",
      tooBig: "That file is over 100 MB. In Notion, export one section at a time.",
      serverNo: "The server said no (HTTP {status}).",
      noWork: "That didn't work.",
      noWorkRetry: "That didn't work. Try again.",
      stay: "They stay where they are. They will not be suggested again for a while.",
      movedFailed: "{moved} moved. {n} could not move.",
      movedOk: "{notes} moved to the Archive.",
      restoredTo: "Restored to {path}.",
      undone: "Undone.",
      restoreNote: "Restore this note",
      undoDream: "Undo this dream",
    },
    es: {
      suggest1: "{n} nota parece sin usar",
      suggestN: "{n} notas parecen sin usar",
      suggestSub1: "Ningún Bot la ha usado en meses. Tú eliges qué se mueve al Archivo. No se elimina nada.",
      suggestSubN: "Ningún Bot las ha usado en meses. Tú eliges qué se mueve al Archivo. No se elimina nada.",
      review: "Revisar",
      importNotion: "Importar desde Notion",
      archive: "Archivo",
      note1: "{n} nota",
      noteN: "{n} notas",
      already1: "{n} página ya estaba y se dejó como estaba",
      alreadyN: "{n} páginas ya estaban y se dejaron como estaban",
      renamed1: "{n} página recibió un nombre nuevo (2) porque ya existe una nota con ese nombre",
      renamedN: "{n} páginas recibieron un nombre nuevo (2) porque ya existe una nota con ese nombre",
      other1: "Se omitió {n} archivo más (tablas y adjuntos)",
      otherN: "Se omitieron {n} archivos más (tablas y adjuntos)",
      noRoom1: "{n} página no cupo: las notas están llenas",
      noRoomN: "{n} páginas no cupieron: las notas están llenas",
      unread1: "No se pudo leer {n} página",
      unreadN: "No se pudieron leer {n} páginas",
      held1: "Se retuvo {n} página porque parece tener una contraseña, una clave o un número de tarjeta: {names}.",
      heldN: "Se retuvieron {n} páginas porque parecen tener una contraseña, una clave o un número de tarjeta: {names}.",
      topLevel: "Nivel superior",
      pages: "páginas",
      folders: "carpetas",
      imagesSkipped: "imágenes omitidas",
      importing: "Importando. Las exportaciones grandes tardan un minuto.",
      looking: "Revisando el archivo...",
      imported: "Importadas",
      inFolder: "Están en la carpeta {root}. No se cambió nada de lo que ya tenías.",
      seeNotes: "Ver las notas",
      importAnother: "Importar otro",
      foundIn: "Encontrado en {name}",
      nothingNew: "No hay nada nuevo para importar: todas las páginas ya están en tus notas.",
      letBots: "Permitir que mis Bots usen estas notas",
      honest: "Apagado: a tus Bots no se les muestran estas notas. Un Bot que busque entre tus archivos igual podría encontrarlas.",
      importN: "Importar {notes}",
      cancel: "Cancelar",
      howExport: "En Notion abre Configuración, elige Exportar todo el contenido del espacio de trabajo, escoge Markdown y CSV, y descarga el archivo. Luego elígelo aquí. No necesitas iniciar sesión en Notion ni ninguna clave. El archivo se queda en tu servidor.",
      chooseFile: "Elegir el archivo de Notion",
      kept: "Se conservan los títulos y las carpetas. Las imágenes no se importan. No se sobrescribe nada: una nota que ya existe se queda donde está.",
      backNotes: "Volver a las notas",
      earlier: "Importaciones anteriores",
      importNum: "Importación {n}",
      idleMonths: "Sin usar desde hace {n} meses",
      idleDays: "Sin usar desde hace {n} días",
      suggestedFor: "Sugeridas para el Archivo",
      pickToMove: "Notas que ningún Bot ha usado en mucho tiempo. Elige las que quieras mover. Las notas movidas se pueden leer, no se eliminan y las puedes restaurar abajo.",
      moveTo: "Mover {n}al Archivo",
      keepThem: "Dejarlas donde están",
      selectNone: "Quitar selección",
      selectAll: "Seleccionar todo",
      nothingSuggest: "Nada que sugerir",
      nothingSuggestSub: "Aquí aparecen las notas que nadie usa en tres meses. Tú decides qué se mueve.",
      inArchive: "En el Archivo",
      loading: "Cargando...",
      restore: "Restaurar",
      archiveEmpty: "El Archivo está vacío",
      archiveEmptySub: "Las notas que muevas aquí se conservan y se pueden restaurar en cualquier momento.",
      tooBig: "Ese archivo pesa más de 100 MB. En Notion, exporta una sección a la vez.",
      serverNo: "El servidor dijo que no (HTTP {status}).",
      noWork: "No funcionó.",
      noWorkRetry: "No funcionó. Inténtalo de nuevo.",
      stay: "Se quedan donde están. No se volverán a sugerir por un tiempo.",
      movedFailed: "{moved} movidas. {n} no se pudieron mover.",
      movedOk: "{notes} movidas al Archivo.",
      restoredTo: "Restaurada en {path}.",
      undone: "Deshecho.",
      restoreNote: "Restaurar esta nota",
      undoDream: "Deshacer esta reflexión",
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

  async function load() {
    st.loading = true;
    try { st.notes = (await MB.api("GET", "/api/vault/tree")).notes || []; st.error = null; }
    catch (err) { st.notes = null; st.error = err.message || "Couldn't load the notes."; }
    st.loading = false;
    paint();
    try { st.sugg = (await MB.api("GET", "/api/vault/archive/suggestions")).notes || []; } catch { st.sugg = []; }
    paint();
  }

  async function openNote(path) {
    st.open = path; st.text = null; paint();
    try { st.text = (await MB.api("GET", `/api/vault/note?path=${encodeURIComponent(path)}`)).text; }
    catch (err) { st.text = `Couldn't open this note. ${err.message || ""}`; }
    st.undo = null;
    if (/^Daily\/.*overnight\.md$/.test(path)) { try { st.undo = (await MB.api("GET", "/api/dream/undo")).last; } catch { st.undo = null; } }
    paint();
  }

  // Frontmatter is shown as one quiet line, not as text.
  function split(text) {
    const m = /^---\n([\s\S]*?)\n---\n?/.exec(text || "");
    if (!m) return { meta: {}, body: text || "" };
    const meta = {};
    for (const l of m[1].split("\n")) { const i = l.indexOf(": "); if (i > 0) meta[l.slice(0, i)] = l.slice(i + 2); }
    return { meta, body: text.slice(m[0].length) };
  }

  const group = (path) => {
    const p = path.split("/");
    if (p.length === 1) return "Home"; // Home.md, the index the server writes
    return p[0] === "Bots" ? `Bots / ${p[1]}` : p[0] === "Archive" ? "Archive" : p[0];
  };

  // [[Note name]] becomes a link to the note with that name (or a path); a link to a note that does not exist yet stays plain text.
  function withLinks(md) {
    const names = new Map();
    for (const n of st.notes || []) {
      const base = n.path.replace(/\.md$/, "");
      const parts = base.toLowerCase().split("/");
      for (let i = 0; i < parts.length; i++) { const k = parts.slice(i).join("/"); if (!names.has(k)) names.set(k, n.path); } // "Topics/Launch" and "Launch" both find the note
    }
    const links = [];
    const src = String(md || "").replace(/\[\[([^\]\n|]{1,150})(?:\|([^\]\n]{1,150}))?\]\]/g, (_, target, label) => {
      const key = target.trim().toLowerCase().replace(/\.md$/, "");
      const path = names.get(key);
      links.push({ path, label: (label || target).trim() });
      return `@@NOTE${links.length - 1}@@`;
    });
    return MB.md(src).replace(/@@NOTE(\d+)@@/g, (_, i) => {
      const l = links[+i];
      return l.path ? `<a href="#" class="brain-link" data-open="${esc(l.path)}">${esc(l.label)}</a>` : `<span class="brain-missing" title="Not written yet">${esc(l.label)}</span>`;
    });
  }

  // A dream's note: every idea (a paragraph or one list line) gets a "Keep this" button. Kept ideas become shared memories;
  // the rest stay only in the note and are never remembered.
  const kept = new Set();
  let blocks = [];
  function thinkingBody(md) {
    blocks = [];
    const out = [];
    for (const raw of String(md).split(/\n{2,}/)) {
      const chunk = raw.trim();
      if (!chunk) continue;
      const lines = chunk.split("\n");
      let buf = [];
      const flush = () => { if (buf.length) { out.push({ kind: "p", text: buf.join(" ") }); buf = []; } };
      for (const l of lines) {
        if (/^#{1,6}\s/.test(l)) { flush(); out.push({ kind: "h", text: l }); }
        else if (/^\s*([-*]|\d+[.)])\s+/.test(l)) { flush(); out.push({ kind: "li", text: l.replace(/^\s*([-*]|\d+[.)])\s+/, "") }); }
        else buf.push(l.trim());
      }
      flush();
    }
    let seenHead = false;
    return out.map((b) => {
      if (b.kind === "h") { if (/^##/.test(b.text)) seenHead = true; return `<div translate="no">${withLinks(b.text)}</div>`; }
      // Text before the first section heading is the note's own intro, not an idea.
      if (!seenHead) return `<div translate="no">${withLinks(b.text)}</div>`;
      const i = blocks.push(b.text.replace(/\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, (_, a, l) => l || a.split("/").pop())) - 1;
      const done = kept.has(blocks[i]);
      return `<div class="brain-idea"><span translate="no">${withLinks(b.kind === "li" ? "- " + b.text : b.text)}</span><button type="button" class="mb-btn sm brain-keep" data-keep="${i}" ${done ? "disabled" : ""}>${done ? "Kept" : "Keep this"}</button></div>`;
    }).join("");
  }

  // ---- Import from Notion and the Archive: two tucked pages inside Notes -------------------------------------------
  const when = (ms) => new Date(ms).toLocaleDateString([], { day: "numeric", month: "short", year: "numeric" });
  const pl = (n, k) => t(n === 1 ? k + "1" : k + "N", { n: n.toLocaleString() }); // "1 note" / "2 notes" (one key pair for each phrase)
  const archiveCount = () => (st.notes || []).filter((n) => n.path.startsWith("Archive/")).length;

  function tools() {
    const n = st.sugg ? st.sugg.length : 0;
    return `${n ? `<div class="d-card brain-suggest"><div class="brain-suggest-t">${esc(pl(n, "suggest"))}</div>
        <div class="mb-sub">${esc(t(n === 1 ? "suggestSub1" : "suggestSubN"))}</div>
        <button class="mb-btn" data-act="page" data-page="archive">${esc(t("review"))}</button></div>` : ""}
      <div class="d-card brain-tucked">
        <button class="mb-row brain-row" data-act="page" data-page="import"><span class="grow">${esc(t("importNotion"))}</span>${CHEV}</button>
        <button class="mb-row brain-row" data-act="page" data-page="archive"><span class="grow">${esc(t("archive"))}</span><span class="mb-sub">${archiveCount()}</span>${CHEV}</button>
      </div>`;
  }

  // The picture of an import: three figures, then one bar for each folder.
  function picture(r) {
    const name = (f) => f.replace(/^Areas\/Notion\/?/, "") || t("topLevel");
    const extra = [r.alreadyThere ? pl(r.alreadyThere, "already") : "", r.renamed ? pl(r.renamed, "renamed") : "", r.otherFiles ? pl(r.otherFiles, "other") : "", r.noRoom ? pl(r.noRoom, "noRoom") : "", r.unreadable ? pl(r.unreadable, "unread") : ""].filter(Boolean);
    return `<div class="brain-pic">
      <div class="brain-figs">
        <div class="brain-fig"><b>${r.pages.toLocaleString()}</b><span>${esc(t("pages"))}</span></div>
        <div class="brain-fig"><b>${(r.folderCount || 0).toLocaleString()}</b><span>${esc(t("folders"))}</span></div>
        <div class="brain-fig"><b>${(r.images || 0).toLocaleString()}</b><span>${esc(t("imagesSkipped"))}</span></div>
      </div>
      ${(r.folders || []).length ? `<div class="d-card brain-flist">${r.folders.map((f) => `<div class="mb-row"><span class="grow brain-pn" translate="no">${esc(name(f.folder))}</span><span class="mb-sub">${f.pages}</span></div>`).join("")}</div>` : ""}
      ${r.heldBack ? `<p class="mb-sub">${esc(t(r.heldBack === 1 ? "held1" : "heldN", { n: r.heldBack.toLocaleString(), names: (r.heldBackNames || []).join(", ") }))}</p>` : ""}
      ${extra.map((x) => `<p class="mb-sub">${esc(x)}.</p>`).join("")}
    </div>`;
  }

  function importPage() {
    const im = st.imp;
    const h = im.history || [];
    let main;
    if (im.busy) main = `<div class="mb-empty"><div class="s">${esc(im.look ? t("importing") : t("looking"))}</div></div>`;
    else if (im.result) main = `<div class="mb-card-head">${esc(t("imported"))}<span class="mb-sub">${esc(pl(im.result.pages, "note"))}</span></div>${picture(im.result)}
        <p class="mb-sub">${esc(t("inFolder", { root: im.result.root }))}</p>
        <div class="brain-acts"><button class="mb-btn" data-act="back">${esc(t("seeNotes"))}</button><button class="mb-btn" data-act="imp-again">${esc(t("importAnother"))}</button></div>`;
    else if (im.look) main = `<div class="mb-card-head">${esc(t("foundIn", { name: im.file.name }))}</div>${im.look.pages ? "" : `<p class="mb-sub">${esc(t("nothingNew"))}</p>`}${picture(im.look)}
        ${im.look.pages ? `<label class="mb-row brain-check"><input type="checkbox" data-imp="bots" ${im.bots ? "checked" : ""}><span class="grow">${esc(t("letBots"))}</span></label><p class="mb-sub">${esc(t("honest"))}</p>` : ""}
        <div class="brain-acts">${im.look.pages ? `<button class="mb-btn" data-act="imp-go">${esc(t("importN", { notes: pl(im.look.pages, "note") }))}</button>` : ""}<button class="mb-btn" data-act="imp-cancel">${esc(t("cancel"))}</button></div>`;
    else main = `<p class="mb-sub">${esc(t("howExport"))}</p>
        <div class="brain-acts"><button class="mb-btn" data-act="imp-pick">${esc(t("chooseFile"))}</button></div>
        <input type="file" id="brain-file" accept=".zip,.md,application/zip" hidden>
        <p class="mb-sub">${esc(t("kept"))}</p>`;
    return `<div class="brain-note">
      <button class="mb-btn ghost sm brain-back" data-act="back">${esc(t("backNotes"))}</button>
      <div class="brain-title">${esc(t("importNotion"))}</div>
      ${im.error ? `<p class="brain-err">${esc(im.error)}</p>` : ""}
      ${main}
      ${h.length && !im.busy ? `<div class="mb-card-head brain-earlier">${esc(t("earlier"))}</div>${h.map((x, i) => `<details class="d-card brain-group"><summary><span class="grow"><span class="brain-pn">${esc(x.name || t("importNum", { n: h.length - i }))}</span><span class="mb-sub brain-pw">${esc(when(x.at))}</span></span><span class="mb-sub">${esc(pl(x.result?.pages || 0, "note"))}</span></summary><div class="brain-pad">${x.result ? picture(x.result) : ""}</div></details>`).join("")}` : ""}
    </div>`;
  }

  function archivePage() {
    const sugg = st.sugg || [];
    const arch = st.archived;
    const name = (p) => p.replace(/\.md$/, "").split("/").slice(-2).join(" / ");
    const idle = (d) => d >= 60 ? t("idleMonths", { n: Math.round(d / 30) }) : t("idleDays", { n: d });
    return `<div class="brain-note">
      <button class="mb-btn ghost sm brain-back" data-act="back">${esc(t("backNotes"))}</button>
      <div class="brain-title">${esc(t("archive"))}</div>
      <div class="mb-card-head">${esc(t("suggestedFor"))}<span class="mb-sub">${sugg.length}</span></div>
      ${sugg.length ? `<p class="mb-sub">${esc(t("pickToMove"))}</p>
        <div class="d-card brain-list">${sugg.map((n) => `<label class="mb-row brain-pick"><input type="checkbox" data-sel="${esc(n.path)}" ${st.sel.has(n.path) ? "checked" : ""}><span class="grow"><span class="brain-pn" translate="no">${esc(name(n.path))}</span><span class="mb-sub brain-pw">${esc(idle(n.idleDays))}</span></span></label>`).join("")}</div>
        <div class="brain-acts"><button class="mb-btn" data-act="arch-go" ${st.sel.size && !st.busy ? "" : "disabled"}>${esc(t("moveTo", { n: st.sel.size ? String(st.sel.size) + " " : "" }))}</button>
        <button class="mb-btn" data-act="arch-keep" ${st.sel.size && !st.busy ? "" : "disabled"}>${esc(t("keepThem"))}</button>
        <button class="mb-btn ghost" data-act="arch-all">${esc(st.sel.size === sugg.length ? t("selectNone") : t("selectAll"))}</button></div>`
        : `<div class="mb-empty"><div class="t">${esc(t("nothingSuggest"))}</div><div class="s">${esc(t("nothingSuggestSub"))}</div></div>`}
      <div class="mb-card-head brain-earlier">${esc(t("inArchive"))}<span class="mb-sub">${arch ? arch.length : ""}</span></div>
      ${!arch ? `<div class="mb-sub">${esc(t("loading"))}</div>` : arch.length ? `<div class="d-card brain-list">${arch.map((n) => `<div class="mb-row"><button class="brain-open grow" data-open="${esc(n.path)}">${esc(name(n.from))}</button><button class="mb-btn sm" data-act="restore" data-path="${esc(n.path)}">${esc(t("restore"))}</button></div>`).join("")}</div>`
        : `<div class="mb-empty"><div class="t">${esc(t("archiveEmpty"))}</div><div class="s">${esc(t("archiveEmptySub"))}</div></div>`}
    </div>`;
  }

  async function openPage(pg) {
    st.page = pg; st.open = null; st.text = null; paint();
    if (pg === "archive") {
      st.sel = new Set();
      try { st.archived = (await MB.api("GET", "/api/vault/archived")).notes || []; } catch { st.archived = []; }
    } else if (pg === "import") {
      try { st.imp.history = (await MB.api("GET", "/api/vault/import/history")).imports || []; } catch { st.imp.history = []; }
    }
    paint();
  }

  async function sendImport(dry) {
    const im = st.imp, f = im.file;
    im.busy = true; im.error = null; paint();
    try {
      const res = await fetch(`/api/vault/import/notion?dry=${dry ? 1 : 0}&bots=${im.bots ? 1 : 0}`, { method: "POST", headers: { "X-Filename": encodeURIComponent(f.name), "Content-Type": "application/octet-stream" }, body: f });
      const data = await res.json().catch(() => ({}));
      if (res.status === 413) throw new Error(t("tooBig"));
      if (!res.ok) throw new Error(data.error || t("serverNo", { status: res.status }));
      if (dry) im.look = data;
      else { im.result = data; im.look = null; im.history = (await MB.api("GET", "/api/vault/import/history").catch(() => ({}))).imports || []; load(); }
    } catch (err) { im.error = err.message || t("noWork"); im.look = null; }
    im.busy = false; paint();
  }

  const refreshArchive = async () => { st.sel = new Set(); st.archived = (await MB.api("GET", "/api/vault/archived")).notes || []; await load(); };

  function paint() {
    if (!root) return;
    const body = root.querySelector("#brain-body");
    if (!body) return;
    root.querySelector(".brain")?.classList.toggle("is-sub", !!st.page && !st.open);
    if (st.page === "import" && !st.open) { body.innerHTML = importPage(); return; }
    if (st.page === "archive" && !st.open) { body.innerHTML = archivePage(); return; }
    if (st.open) {
      const { meta, body: md } = split(st.text);
      const info = [meta.bot, meta.kind, meta.updated && new Date(meta.updated).toLocaleDateString((window.MBI18N ? MBI18N.locale : "en-US"), { day: "numeric", month: "short", year: "numeric" })].filter(Boolean).join(" · ");
      body.innerHTML = `<div class="brain-note">
        <div class="brain-acts"><button class="mb-btn ghost sm brain-back" data-act="back">Back to the notes</button>
        ${st.open.startsWith("Archive/") ? `<button class="mb-btn sm" data-act="restore" data-path="${esc(st.open)}">${esc(t("restoreNote"))}</button>` : ""}
        ${st.undo && st.undo.path === st.open ? `<button class="mb-btn sm" data-act="undo-dream" data-id="${esc(String(st.undo.dreamId))}">${esc(t("undoDream"))}</button>` : ""}</div>
        <div class="brain-path" translate="no">${esc(st.open)}</div>
        ${info ? `<div class="mb-sub brain-meta">${MB.u(info)}${meta.outside === "true" ? " · holds text from outside" : ""}</div>` : ""}
        ${st.text == null ? `<div class="mb-sub">Loading...</div>` : `<div class="brain-text"${meta.status === "thinking" ? "" : ' translate="no"'}>${meta.status === "thinking" ? thinkingBody(md) : withLinks(md)}</div>`}
      </div>`;
      return;
    }
    if (st.error) { body.innerHTML = `<div class="mb-empty"><div class="t">The notes didn't load</div><div class="s">${esc(st.error)}</div><button class="mb-btn sm" data-act="reload">Try again</button></div>`; return; }
    if (!st.notes) { body.innerHTML = `<div class="mb-empty"><div class="s">Loading...</div></div>`; return; }
    if (!st.notes.length) {
      body.innerHTML = `<div class="mb-empty"><div class="t">No notes yet</div><div class="s">Your Bots write here as they work: what happened, what was decided, what they learned.</div></div>${tools()}`;
      return;
    }
    const groups = new Map();
    for (const n of st.notes) { const g = group(n.path); if (!groups.has(g)) groups.set(g, []); groups.get(g).push(n); }
    // The brain's own order: about you and your work first, the Bots' own folders last.
    const ORDER = ["Home", "Me", "Projects", "Areas", "People", "Ideas", "Shared", "Daily"];
    const rank = (g) => { const i = ORDER.indexOf(g); return i >= 0 ? i : g === "Archive" ? 99 : 50; };
    body.innerHTML = [...groups].sort((a, b) => rank(a[0]) - rank(b[0]) || a[0].localeCompare(b[0])).map(([g, list]) => {
      list.sort((a, b) => b.modified - a.modified);
      const shown = list.slice(0, 12), more = list.length - shown.length;
      return `<details class="d-card brain-group" data-g="${esc(g)}" ${(opened.has(g) || (!touched && groups.size <= 3)) ? "open" : ""}><summary>${MB.u(g)}<span class="mb-sub">${list.length}</span></summary>
        ${shown.map((n) => `<button class="mb-row brain-row" data-open="${esc(n.path)}"><span class="grow">${n.path === "Home.md" && !n.path.split("/").slice(g.startsWith("Bots") ? 2 : 1).join(" / ") ? "Index of all notes" : MB.u((n.path.split("/").slice(g.startsWith("Bots") ? 2 : 1).join(" / ") || n.path).replace(/\.md$/, ""))}</span></button>`).join("")}
        ${more > 0 ? `<div class="mb-sub brain-more">${more} older notes. Download the notes to see them all.</div>` : ""}</details>`;
    }).join("") + tools();
  }

  function render(el) {
    root = el;
    el.innerHTML = `<div class="brain">
      <p class="mb-sub brain-intro">The notes your Bots keep as they work. Every Bot can read and write them. You read here.</p>
      <div class="brain-acts"><a class="mb-btn sm" href="/api/vault/download" download="vectobots-vault.zip">Download notes</a></div>
      <div id="brain-body"></div></div>`;
    el.addEventListener("toggle", (e) => {
      const d = e.target.closest?.("details.brain-group");
      if (!d) return;
      touched = true;
      if (d.open) opened.add(d.dataset.g); else opened.delete(d.dataset.g);
    }, true);
    el.addEventListener("change", (e) => {
      const sel = e.target.closest("[data-sel]");
      if (sel) { if (sel.checked) st.sel.add(sel.dataset.sel); else st.sel.delete(sel.dataset.sel); return void paint(); }
      if (e.target.matches("[data-imp=bots]")) { st.imp.bots = e.target.checked; return; }
      if (e.target.id === "brain-file" && e.target.files?.[0]) {
        st.imp.file = e.target.files[0]; st.imp.result = null; st.imp.look = null;
        sendImport(true);
      }
    });
    el.addEventListener("click", (e) => {
      const k = e.target.closest("[data-keep]");
      if (k) {
        const text = blocks[+k.dataset.keep];
        if (!text || k.disabled) return;
        k.disabled = true;
        MB.api("POST", "/api/memories", { scope: "shared", kind: "idea", text }).then(
          () => { kept.add(text); k.textContent = "Kept"; MB.toast("Kept. Your Bots will remember this."); },
          (err) => { k.disabled = false; MB.toast(err.message || "That didn't work. Try again."); },
        );
        return;
      }
      const o = e.target.closest("[data-open]");
      if (o) { e.preventDefault(); return void openNote(o.dataset.open); }
      const a = e.target.closest("[data-act]");
      if (!a) return;
      if (a.dataset.act === "back") { if (st.open) { st.open = null; st.text = null; } else { st.page = null; } paint(); }
      if (a.dataset.act === "page") return void openPage(a.dataset.page);
      if (a.dataset.act === "imp-pick") return void root.querySelector("#brain-file")?.click();
      if (a.dataset.act === "imp-go") return void sendImport(false);
      if (a.dataset.act === "imp-cancel") { st.imp.look = null; st.imp.file = null; st.imp.bots = false; return void paint(); }
      if (a.dataset.act === "imp-again") { st.imp.result = null; st.imp.file = null; st.imp.bots = false; return void paint(); }
      if (a.dataset.act === "arch-all") { st.sel = st.sel.size === (st.sugg || []).length ? new Set() : new Set((st.sugg || []).map((n) => n.path)); return void paint(); }
      if (a.dataset.act === "arch-go" || a.dataset.act === "arch-keep") {
        const keep = a.dataset.act === "arch-keep", paths = [...st.sel];
        st.busy = true; paint();
        MB.api("POST", keep ? "/api/vault/archive/keep" : "/api/vault/archive", { paths }).then(
          async (r) => { st.busy = false; MB.toast(keep ? t("stay") : r.failed?.length ? t("movedFailed", { moved: r.moved, n: r.failed.length }) : t("movedOk", { notes: pl(r.moved, "note") })); await refreshArchive(); paint(); },
          (err) => { st.busy = false; MB.toast(err.message || t("noWorkRetry")); paint(); },
        );
        return;
      }
      if (a.dataset.act === "restore") {
        a.disabled = true;
        MB.api("POST", "/api/vault/restore", { path: a.dataset.path }).then(
          async (r) => { MB.toast(t("restoredTo", { path: r.restored.replace(/\.md$/, "") })); if (st.open) { st.open = null; st.text = null; } await refreshArchive(); paint(); },
          (err) => { a.disabled = false; MB.toast(err.message || t("noWorkRetry")); },
        );
        return;
      }
      if (a.dataset.act === "undo-dream") {
        a.disabled = true;
        MB.api("POST", "/api/dream/undo", { id: +a.dataset.id }).then(
          (r) => { MB.toast(r.message || t("undone")); st.open = null; st.text = null; st.undo = null; load(); },
          (err) => { a.disabled = false; MB.toast(err.message || t("noWorkRetry")); },
        );
        return;
      }
      if (a.dataset.act === "reload") { st.error = null; load(); }
    });
    st.open = null; st.text = null; st.page = null;
    paint(); load();
    if (pending) { const p = pending; pending = null; openNote(p); }
  }

  // Already on the Notes page: open the note here (the page is not drawn again, so "pending" would wait for ever).
  MB.notes = { open(path, from = null) { MB.notes.backTo = from; if (MB.state.view === "notes" && root?.isConnected) return void openNote(path); pending = path; MB.openView("notes"); } };
  // Back goes where you came from: a hint left by Memory only counts while you stay on the Notes page.
  addEventListener("hashchange", (e) => { let from = ""; try { from = new URL(e.oldURL).hash; } catch { /* no old address */ } if (MB.notes && !(new URL(e.newURL).hash === "#view=notes" && from === "#view=memory")) MB.notes.backTo = null; });
  MB.on("notes", () => { if (MB.state.view === "notes" && root?.isConnected && !st.open) load(); });

  MB.view({
    id: "notes",
    title: "Notes",
    order: 52,
    nav: false,
    icon: `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M5 4h11a3 3 0 013 3v13H8a3 3 0 01-3-3V4zM5 17a3 3 0 013-3h11"/></svg>`,
    render,
  });
})();
