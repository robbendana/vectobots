// VectoBots feature: Spaces. A Space groups chats (Bot chats and Group chats), Library files and memory cards.
// A Bot that answers in a Space recalls the Space's memory first. To leave this feature out, remove its script and link
// tags in index.html and the three small hooks in app.js (all guarded by MB.spaces).
// Every word is in T below (English and Mexican Spanish), shown through t().
(() => {
  const T = {
    en: {
      title: "Spaces", lib: "Library", lead: "Keep the chats, files and memory of one job together.", newSpace: "New Space", nameLabel: "Name", namePh: "For example: Autumn launch",
      create: "Create", cancel: "Cancel", active: "Active", archived: "Archived", trash: "Trash", none: "No Spaces yet", noneSub: "Make one to keep a chat, its files and what your Bots should remember in one place.",
      noneArch: "Nothing archived", noneTrash: "The Trash is empty", back: "Spaces", chats: "Chats", files: "Files", memory: "Memory", rename: "Rename", archive: "Archive", unarchive: "Bring back",
      del: "Move to Trash", delForever: "Delete for good", restore: "Restore", more: "Space actions", loading: "Loading...", wrong: "That didn't work. Try again.", noName: "Give the Space a name.",
      nChats: "{n} chats", nFiles: "{n} files", nMem: "{n} memories", nChat1: "1 chat", nFile1: "1 file", nMem1: "1 memory", retry: "Try again", inSpaceOff: "In Space: {name} (archived or in the Trash)", chatsEmpty: "No chats here yet. Add one, or use Add to a Space inside a chat.", filesEmpty: "No files here yet.",
      addChat: "Add a chat", addFile: "Add a file", remove: "Remove", pick: "Choose", botChat: "Chat with {name}", groupChat: "Group chat", addTo: "Add to a Space", addToTitle: "Add {name} to a Space",
      inSpace: "In Space: {name}", chooseSpace: "Choose a Space", add: "Add", added: "Added to {name}.", removed: "Removed.", noSpacesYet: "No Spaces yet. Type a name to make one.", orNew: "Or make a new one",
      memEmpty: "Nothing remembered in this Space yet.", memLead: "These notes stay in this Space. Bots in it use them first and are told not to copy them elsewhere. What a Bot learns while working here can still end up in its own memory.", memPh: "What should be remembered here?", memAdd: "Remember", memSearch: "Search this memory",
      pin: "Pin", unpin: "Unpin", edit: "Edit", save: "Save", forget: "Forget", forgetAsk: "Forget this?", forgetBody: "Your Bots will no longer remember it.", pinned: "Pinned",
      archAsk: "Archive {name}?", archBody: "It is hidden from the list. Its chats, files and memory are kept, and its memory stops helping its chats until you bring it back.",
      delAsk: "Move {name} to the Trash?", delBody: "Nothing is erased yet. You can restore it from the Trash.", foreverAsk: "Delete {name} for good?", foreverBody: "Its list of chats and files goes, and so does every memory kept in it. The chats and files themselves stay where they are.",
      export: "Download memory", noFiles: "No files in the Library yet.", noChats: "Nothing left to add.", fileLabel: "File", renameTitle: "Rename Space", saved: "Saved.", exportTitle: "Download this Space's memory",
    },
    es: {
      title: "Espacios", lib: "Biblioteca", lead: "Junta los chats, archivos y memoria de un mismo trabajo.", newSpace: "Nuevo Espacio", nameLabel: "Nombre", namePh: "Por ejemplo: Lanzamiento de otoño",
      create: "Crear", cancel: "Cancelar", active: "Activos", archived: "Archivados", trash: "Papelera", none: "Aún no hay Espacios", noneSub: "Crea uno para tener en un solo lugar un chat, sus archivos y lo que tus Bots deben recordar.",
      noneArch: "Nada archivado", noneTrash: "La papelera está vacía", back: "Espacios", chats: "Chats", files: "Archivos", memory: "Memoria", rename: "Cambiar nombre", archive: "Archivar", unarchive: "Recuperar",
      del: "Mover a la papelera", delForever: "Borrar para siempre", restore: "Restaurar", more: "Acciones del Espacio", loading: "Cargando...", wrong: "No funcionó. Inténtalo de nuevo.", noName: "Ponle un nombre al Espacio.",
      nChats: "{n} chats", nFiles: "{n} archivos", nMem: "{n} recuerdos", nChat1: "1 chat", nFile1: "1 archivo", nMem1: "1 recuerdo", retry: "Intentar de nuevo", inSpaceOff: "En el Espacio: {name} (archivado o en la papelera)", chatsEmpty: "Aún no hay chats aquí. Agrega uno, o usa Agregar a un Espacio dentro de un chat.", filesEmpty: "Aún no hay archivos aquí.",
      addChat: "Agregar un chat", addFile: "Agregar un archivo", remove: "Quitar", pick: "Elegir", botChat: "Chat con {name}", groupChat: "Chat de grupo", addTo: "Agregar a un Espacio", addToTitle: "Agregar {name} a un Espacio",
      inSpace: "En el Espacio: {name}", chooseSpace: "Elige un Espacio", add: "Agregar", added: "Agregado a {name}.", removed: "Quitado.", noSpacesYet: "Aún no hay Espacios. Escribe un nombre para crear uno.", orNew: "O crea uno nuevo",
      memEmpty: "Aún no se recuerda nada en este Espacio.", memLead: "Estas notas se quedan en este Espacio. Los Bots que están en él las usan primero y se les dice que no las copien a otro lado. Lo que un Bot aprende mientras trabaja aquí aún puede quedar en su propia memoria.", memPh: "¿Qué hay que recordar aquí?", memAdd: "Recordar", memSearch: "Buscar en esta memoria",
      pin: "Fijar", unpin: "Quitar fijado", edit: "Editar", save: "Guardar", forget: "Olvidar", forgetAsk: "¿Olvidar esto?", forgetBody: "Tus Bots ya no lo recordarán.", pinned: "Fijado",
      archAsk: "¿Archivar {name}?", archBody: "Se oculta de la lista. Sus chats, archivos y memoria se conservan, y su memoria deja de ayudar a sus chats hasta que lo recuperes.",
      delAsk: "¿Mover {name} a la papelera?", delBody: "Todavía no se borra nada. Puedes restaurarlo desde la papelera.", foreverAsk: "¿Borrar {name} para siempre?", foreverBody: "Se va su lista de chats y archivos, y también cada recuerdo guardado en él. Los chats y archivos siguen donde están.",
      export: "Descargar memoria", noFiles: "Aún no hay archivos en la Biblioteca.", noChats: "No queda nada por agregar.", fileLabel: "Archivo", renameTitle: "Cambiar nombre del Espacio", saved: "Guardado.", exportTitle: "Descargar la memoria de este Espacio",
    },
  };
  const lang = () => {
    let l = "";
    try { l = MB.lang || document.documentElement.lang || navigator.language || "en"; } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = T[lang()][key] ?? T.en[key] ?? key;
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };
  const esc = (x) => MB.esc(x);
  const fail = (err) => MB.toast((err && err.message) || t("wrong"), { kind: "error" });

  const st = { list: null, mode: "active", open: null, space: null, tab: "chats", mem: null, q: "", editing: null, error: null };
  let root = null;

  const ICON = {
    space: `<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l9 5-9 5-9-5 9-5zM3 13l9 5 9-5M3 17.5l9 5 9-5" transform="translate(0 -1)"/></svg>`,
    dots: `<svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor"><circle cx="5" cy="12" r="1.7"/><circle cx="12" cy="12" r="1.7"/><circle cx="19" cy="12" r="1.7"/></svg>`,
  };

  // ---------------------------------------------------------------- data
  async function loadList() {
    try {
      st.list = (await MB.api("GET", `/api/spaces${st.mode === "archived" ? "?archived=1" : st.mode === "trash" ? "?trash=1" : ""}`)).spaces || [];
      st.error = null;
    } catch (err) { st.list = null; st.error = err.message || t("wrong"); }
    paint();
  }
  async function loadOne() {
    if (!st.open) return;
    try {
      st.space = await MB.api("GET", `/api/spaces/${encodeURIComponent(st.open)}`);
      if (st.tab === "memory") await loadMem(true);
      st.error = null;
    } catch (err) { st.space = null; st.error = err.message || t("wrong"); }
    paint();
  }
  async function loadMem(quiet) {
    try { st.mem = (await MB.api("GET", `/api/memories?scope=${encodeURIComponent(st.space.scope)}${st.q ? `&q=${encodeURIComponent(st.q)}` : ""}`)).memories || []; }
    catch (err) { st.mem = []; if (!quiet) fail(err); }
    if (!quiet) paint();
  }
  const reload = () => (st.open ? loadOne() : loadList());

  // ---------------------------------------------------------------- drawing
  const one = (n, many, single) => (n === 1 ? t(single) : t(many, { n }));
  const counts = (s) => [one(s.counts.chats, "nChats", "nChat1"), one(s.counts.files, "nFiles", "nFile1"), one(s.counts.memories, "nMem", "nMem1")].join(" · ");

  function paint() {
    if (!root) return;
    const body = root.querySelector("#spc-body");
    if (!body) return;
    if (st.error) { body.innerHTML = `<div class="mb-empty"><div class="s">${esc(st.error)}</div><button class="k-btn" data-a="reload">${esc(t("retry"))}</button></div>`; return; }
    // A draw keeps what is being typed in the "remember" box, and its focus.
    const old = body.querySelector("#spc-new"), draft = old ? old.value : "", had = old && document.activeElement === old;
    body.innerHTML = st.open ? pageHtml() : listHtml();
    const neu = body.querySelector("#spc-new");
    if (neu && draft) neu.value = draft;
    if (neu && had) neu.focus({ preventScroll: true });
  }

  // Spaces live inside the Library: the strip at the top of the Library ("Files", "Spaces"), the same on a laptop and a phone.
  const libTabs = (on) => `<div class="mb-tabs mbf-tabs" role="tablist" aria-label="${esc(t("lib"))}">${["files", "spaces"].map((k) => `<button type="button" role="tab" data-libtab="${k}" class="${on === k ? "on" : ""}" aria-selected="${on === k}">${esc(k === "files" ? t("files") : t("title"))}</button>`).join("")}</div>`;

  function listHtml() {
    const seg = `<div class="k-seg spc-seg" role="tablist">${["active", "archived", "trash"].map((m) => `<button type="button" role="tab" data-mode="${m}" class="${st.mode === m ? "on" : ""}" aria-selected="${st.mode === m}">${esc(t(m))}</button>`).join("")}</div>`;
    const intro = `<p class="mb-sub spc-intro">${esc(t("lead"))}</p>`;
    const head = `${intro}<div class="spc-bar">${seg}<span class="spc-grow"></span><button type="button" class="k-btn primary" data-a="new">${esc(t("newSpace"))}</button></div>`;
    if (!st.list) return `${head}<div class="mb-empty"><div class="s">${esc(t("loading"))}</div></div>`;
    if (!st.list.length) {
      const [a, b] = st.mode === "active" ? [t("none"), t("noneSub")] : [st.mode === "archived" ? t("noneArch") : t("noneTrash"), ""];
      return `${head}<div class="mb-empty"><div class="t">${esc(a)}</div>${b ? `<div class="s">${esc(b)}</div>` : ""}</div>`;
    }
    return `${head}<div class="d-card spc-list">${st.list.map((s) => `<div class="mb-row spc-row">
        <button type="button" class="spc-open" data-open="${esc(s.id)}"><span class="spc-name">${esc(s.name)}</span><span class="mb-sub spc-counts">${esc(counts(s))}</span></button>
        ${st.mode === "trash" ? `<button type="button" class="k-btn sm" data-restore="${esc(s.id)}">${esc(t("restore"))}</button><button type="button" class="k-btn sm danger" data-forever="${esc(s.id)}">${esc(t("delForever"))}</button>`
          : st.mode === "archived" ? `<button type="button" class="k-btn sm" data-unarch="${esc(s.id)}">${esc(t("unarchive"))}</button>` : ""}
      </div>`).join("")}</div>`;
  }

  function pageHtml() {
    const s = st.space;
    if (!s) return `<div class="mb-empty"><div class="s">${esc(t("loading"))}</div></div>`;
    const tabs = ["chats", "files", "memory"].map((k) => `<button type="button" role="tab" data-tab="${k}" class="${st.tab === k ? "on" : ""}" aria-selected="${st.tab === k}">${esc(t(k))}<span class="spc-n">${k === "memory" ? s.counts.memories : s.counts[k]}</span></button>`).join("");
    return `<div class="spc-head"><h2 class="spc-title">${esc(s.name)}</h2><button type="button" class="k-ibtn spc-menu" data-a="menu" aria-haspopup="menu" aria-label="${esc(t("more"))}" title="${esc(t("more"))}">${ICON.dots}</button></div>
      <div class="mb-tabs spc-tabs" role="tablist">${tabs}</div>
      ${st.tab === "chats" ? chatsHtml(s) : st.tab === "files" ? filesHtml(s) : memHtml(s)}`;
  }

  function chatsHtml(s) {
    const items = s.items.filter((i) => i.kind !== "file");
    const rows = items.map((i) => `<div class="mb-row spc-row"><button type="button" class="spc-open" data-chat="${esc(i.kind)}:${esc(i.refId)}"><span class="spc-name">${esc(i.name)}</span><span class="mb-sub">${esc(i.kind === "group" ? t("groupChat") : t("botChat", { name: i.name }))}</span></button>
        <button type="button" class="k-btn sm quiet" data-rm="${esc(i.kind)}:${esc(i.refId)}">${esc(t("remove"))}</button></div>`).join("");
    return `<div class="spc-bar"><span class="spc-grow"></span><button type="button" class="k-btn" data-a="add-chat">${esc(t("addChat"))}</button></div>
      ${items.length ? `<div class="d-card spc-list">${rows}</div>` : `<div class="mb-empty"><div class="s">${esc(t("chatsEmpty"))}</div></div>`}`;
  }

  function filesHtml(s) {
    const items = s.items.filter((i) => i.kind === "file");
    const rows = items.map((i) => `<div class="mb-row spc-row"><a class="spc-open" href="/api/files/${encodeURIComponent(i.refId)}" download><span class="spc-name">${esc(i.name)}</span><span class="mb-sub">${esc(t("fileLabel"))}</span></a>
        <button type="button" class="k-btn sm quiet" data-rm="file:${esc(i.refId)}">${esc(t("remove"))}</button></div>`).join("");
    return `<div class="spc-bar"><span class="spc-grow"></span><button type="button" class="k-btn" data-a="add-file">${esc(t("addFile"))}</button></div>
      ${items.length ? `<div class="d-card spc-list">${rows}</div>` : `<div class="mb-empty"><div class="s">${esc(t("filesEmpty"))}</div></div>`}`;
  }

  function memHtml(s) {
    const cards = st.mem || [];
    const rows = cards.map((m) => {
      if (st.editing === m.id) {
        return `<div class="mb-row spc-mrow"><textarea class="mb-input spc-edit" id="spc-edit" rows="3" maxlength="600" aria-label="${esc(t("edit"))}">${esc(m.text)}</textarea>
          <div class="spc-macts"><button type="button" class="k-btn sm primary" data-msave="${m.id}">${esc(t("save"))}</button><button type="button" class="k-btn sm quiet" data-mcancel="1">${esc(t("cancel"))}</button></div></div>`;
      }
      const file = m.origin === "profile" || m.origin === "journal";
      return `<div class="mb-row spc-mrow"><div class="spc-mtext">${m.pinned ? `<span class="spc-pin">${esc(t("pinned"))}</span>` : ""}${esc(m.text)}</div>
        <div class="spc-macts"><button type="button" class="k-btn sm quiet" data-mpin="${m.id}" data-pinned="${m.pinned ? 1 : 0}">${esc(m.pinned ? t("unpin") : t("pin"))}</button>
        ${file ? "" : `<button type="button" class="k-btn sm quiet" data-medit="${m.id}">${esc(t("edit"))}</button>`}
        <button type="button" class="k-btn sm quiet danger" data-mforget="${m.id}">${esc(t("forget"))}</button></div></div>`;
    }).join("");
    return `<p class="mb-sub spc-lead">${esc(t("memLead"))}</p>
      <div class="spc-add"><label class="spc-addbox"><span class="sr-only">${esc(t("memPh"))}</span><input id="spc-new" class="mb-input" type="text" maxlength="600" placeholder="${esc(t("memPh"))}" autocomplete="off"></label><button type="button" class="k-btn ${st.editing ? "" : "primary"}" data-a="mem-add">${esc(t("memAdd"))}</button></div>
      <div class="spc-bar"><label class="mb-search spc-search"><input id="spc-mq" type="search" placeholder="${esc(t("memSearch"))}" aria-label="${esc(t("memSearch"))}" value="${esc(st.q)}" autocomplete="off"></label>
        <a class="k-btn sm quiet" href="/api/memories/export?format=md&scope=${encodeURIComponent(s.scope)}" download="space-memory.md" title="${esc(t("exportTitle"))}">${esc(t("export"))}</a></div>
      ${cards.length ? `<div class="d-card spc-list">${rows}</div>` : `<div class="mb-empty"><div class="s">${esc(t("memEmpty"))}</div></div>`}`;
  }

  // ---------------------------------------------------------------- actions
  const nameDialog = ({ title, value = "", ok, onOk }) => MB.dialog({
    title,
    body: `<label class="mb-field spc-field"><span class="mb-sub">${esc(t("nameLabel"))}</span><input id="spc-name-in" type="text" maxlength="80" value="${esc(value)}" placeholder="${esc(t("namePh"))}" autocomplete="off"></label>`,
    actions: [{ label: t("cancel") }, { label: ok, kind: "primary", onClick: async (el) => {
      const v = el.querySelector("#spc-name-in").value.trim();
      if (!v) { MB.toast(t("noName"), { kind: "error" }); return false; }
      try { await onOk(v); } catch (err) { fail(err); return false; }
    } }],
  });

  function newSpace() {
    nameDialog({ title: t("newSpace"), ok: t("create"), onOk: async (name) => {
      const s = await MB.api("POST", "/api/spaces", { name });
      st.mode = "active"; st.open = s.id; st.tab = "chats"; st.space = null; st.q = ""; await loadOne();
    } });
  }

  async function ask(kind, name, body, ok, danger) {
    return MB.confirm({ title: t(kind, { name }), body: t(body, { name }), ok: t(ok), danger, cancel: t("cancel") });
  }

  function spaceMenu(btn) {
    const s = st.space;
    if (!s) return;
    MB.menu(btn, [
      { label: t("rename"), onClick: () => nameDialog({ title: t("renameTitle"), value: s.name, ok: t("save"), onOk: async (name) => { await MB.api("PUT", `/api/spaces/${s.id}`, { name }); await loadOne(); } }) },
      s.archived ? { label: t("unarchive"), onClick: () => setArchived(s, false) } : { label: t("archive"), onClick: () => archive(s) },
      "-",
      { label: t("del"), danger: true, onClick: () => trash(s) },
    ], { label: t("more") });
  }
  async function setArchived(s, a) { try { await MB.api("PUT", `/api/spaces/${s.id}`, { archived: a }); st.open = null; st.space = null; await loadList(); } catch (err) { fail(err); } }
  async function archive(s) { if (await ask("archAsk", s.name, "archBody", "archive", false)) setArchived(s, true); }
  async function trash(s) {
    if (!(await ask("delAsk", s.name, "delBody", "del", true))) return;
    try { await MB.api("DELETE", `/api/spaces/${s.id}`); st.open = null; st.space = null; st.mode = "active"; await loadList(); } catch (err) { fail(err); }
  }
  async function forever(id) {
    const s = (st.list || []).find((x) => x.id === id);
    if (!s || !(await ask("foreverAsk", s.name, "foreverBody", "delForever", true))) return;
    try { await MB.api("DELETE", `/api/spaces/${id}?purge=1`); await loadList(); } catch (err) { fail(err); }
  }

  // A list to pick from, in the app's own dialog.
  function picker({ title, options, empty, onPick }) {
    if (!options.length) return void MB.toast(empty);
    MB.dialog({
      title, body: `<div class="spc-pick" role="listbox">${options.map((o, i) => `<button type="button" role="option" class="k-btn spc-pick-b" data-i="${i}">${esc(o.label)}</button>`).join("")}</div>`,
      actions: [{ label: t("cancel") }],
    });
    document.querySelector(".k-dialog .spc-pick")?.addEventListener("click", async (e) => {
      const b = e.target.closest("[data-i]");
      if (!b) return;
      MB.closeMenu();
      try { await onPick(options[+b.dataset.i]); } catch (err) { fail(err); }
    });
  }

  async function addChat() {
    const taken = new Set(st.space.items.map((i) => `${i.kind}:${i.refId}`));
    let groups = [];
    try { const g = await MB.api("GET", "/api/groups"); groups = Array.isArray(g) ? g : g.groups || g.chats || []; } catch { /* no Group chats */ }
    const options = [
      ...MB.bots().filter((b) => !b.hidden && !taken.has(`chat:${b.id}`)).map((b) => ({ kind: "chat", ref: b.id, label: t("botChat", { name: b.name }) })),
      ...groups.filter((g) => g.status !== "archived" && !taken.has(`group:${g.id}`)).map((g) => ({ kind: "group", ref: g.id, label: `${g.name} (${t("groupChat")})` })),
    ];
    picker({ title: t("addChat"), options, empty: t("noChats"), onPick: async (o) => { await MB.api("POST", `/api/spaces/${st.open}/items`, { kind: o.kind, refId: o.ref }); await loadOne(); } });
  }
  async function addFile() {
    const taken = new Set(st.space.items.filter((i) => i.kind === "file").map((i) => String(i.refId)));
    let files = [];
    try { const f = await MB.api("GET", "/api/files"); files = Array.isArray(f) ? f : f.files || []; } catch { /* none */ }
    const options = files.filter((f) => !f.deleted_at && !f.deletedAt && !taken.has(String(f.id))).slice(0, 100).map((f) => ({ ref: f.id, label: f.name }));
    picker({ title: t("addFile"), options, empty: t("noFiles"), onPick: async (o) => { await MB.api("POST", `/api/spaces/${st.open}/items`, { kind: "file", refId: String(o.ref) }); await loadOne(); } });
  }

  // "Add to a Space" from a chat: pick a Space, or type a name to make a new one.
  async function addDialog(kind, ref, name) {
    let spaces = [], current = null;
    try { spaces = (await MB.api("GET", "/api/spaces")).spaces || []; } catch (err) { return void fail(err); }
    try { current = (await MB.api("GET", `/api/spaces/of?kind=${kind}&ref=${encodeURIComponent(ref)}`)).space; } catch { /* none */ }
    const done = (sp) => MB.toast(t("added", { name: sp.name }));
    MB.dialog({
      title: t("addToTitle", { name }),
      body: `${current ? `<p class="mb-sub">${esc(t(current.archived || current.deleted ? "inSpaceOff" : "inSpace", { name: current.name }))}</p>` : ""}
        ${spaces.length ? `<label class="mb-field spc-field"><span class="mb-sub">${esc(t("chooseSpace"))}</span><select id="spc-pick">${spaces.map((s) => `<option value="${esc(s.id)}" ${current && current.id === s.id ? "selected" : ""}>${esc(s.name)}</option>`).join("")}</select></label>` : `<p class="mb-sub">${esc(t("noSpacesYet"))}</p>`}
        <label class="mb-field spc-field"><span class="mb-sub">${esc(t("orNew"))}</span><input id="spc-name-in" type="text" maxlength="80" placeholder="${esc(t("namePh"))}" autocomplete="off"></label>`,
      actions: [{ label: t("cancel") }, { label: t("add"), kind: "primary", onClick: async (el) => {
        try {
          const fresh = el.querySelector("#spc-name-in").value.trim();
          const sp = fresh ? await MB.api("POST", "/api/spaces", { name: fresh }) : spaces.find((s) => s.id === el.querySelector("#spc-pick")?.value);
          if (!sp) { MB.toast(t("chooseSpace"), { kind: "error" }); return false; }
          await MB.api("POST", `/api/spaces/${sp.id}/items`, { kind, refId: ref });
          done(sp);
        } catch (err) { fail(err); return false; }
      } }],
    });
  }

  async function memAdd() {
    const inp = root.querySelector("#spc-new");
    const text = inp?.value.trim();
    if (!text) return;
    try { await MB.api("POST", "/api/memories", { scope: st.space.scope, kind: "fact", text }); inp.value = ""; await loadOne(); root.querySelector("#spc-new")?.focus(); } catch (err) { fail(err); }
  }

  function onClick(e) {
    const b = e.target.closest("button, a");
    if (!b || !root.contains(b)) return;
    const d = b.dataset;
    if (d.libtab === "files") return void MB.openView("library");
    if (d.libtab === "spaces") { if (st.open) { st.open = null; st.space = null; paint(); loadList(); } return; }
    if (d.mode) { st.mode = d.mode; st.list = null; paint(); return void loadList(); }
    if (d.open) { st.open = d.open; st.space = null; st.tab = "chats"; st.q = ""; st.mem = null; st.editing = null; paint(); return void loadOne(); }
    if (d.restore) return void MB.api("POST", `/api/spaces/${d.restore}/restore`).then(loadList, fail);
    if (d.unarch) return void MB.api("PUT", `/api/spaces/${d.unarch}`, { archived: false }).then(loadList, fail);
    if (d.forever) return void forever(d.forever);
    if (d.tab) { st.tab = d.tab; st.editing = null; paint(); return void (d.tab === "memory" ? loadMem().then(() => root.querySelector("#spc-new")?.blur()) : null); }
    if (d.chat) { const [k, ...r] = d.chat.split(":"); const ref = r.join(":"); MB.openView && (k === "group" ? (location.hash = `view=group&id=${encodeURIComponent(ref)}`) : (location.hash = `bot=${encodeURIComponent(ref)}`)); return; }
    if (d.rm) { const [k, ...r] = d.rm.split(":"); return void MB.api("DELETE", `/api/spaces/${st.open}/items?kind=${k}&ref=${encodeURIComponent(r.join(":"))}`).then(() => { MB.toast(t("removed")); return loadOne(); }, fail); }
    if (d.mpin) return void MB.api("PUT", `/api/memories/${d.mpin}`, { pinned: d.pinned !== "1" }).then(() => loadOne(), fail);
    if (d.medit) { st.editing = +d.medit; paint(); return void root.querySelector("#spc-edit")?.focus(); }
    if (d.mcancel) { st.editing = null; return void paint(); }
    if (d.msave) { const v = root.querySelector("#spc-edit")?.value.trim(); if (!v) return; st.editing = null; return void MB.api("PUT", `/api/memories/${d.msave}`, { text: v }).then(() => loadOne(), (err) => { fail(err); loadOne(); }); }
    if (d.mforget) {
      return void MB.confirm({ title: t("forgetAsk"), body: t("forgetBody"), ok: t("forget"), danger: true, cancel: t("cancel") })
        .then((yes) => yes && MB.api("DELETE", `/api/memories/${d.mforget}`).then(() => loadOne(), fail));
    }
    switch (d.a) {
      case "new": return newSpace();
      case "menu": return spaceMenu(b);
      case "add-chat": return void addChat();
      case "add-file": return void addFile();
      case "mem-add": return void memAdd();
      case "reload": st.error = null; return void reload();
      default:
    }
  }

  let qTimer = null;
  function onInput(e) {
    if (e.target.id !== "spc-mq") return;
    st.q = e.target.value;
    clearTimeout(qTimer);
    qTimer = setTimeout(async () => { await loadMem(true); const keep = st.q; const f = root.querySelector("#spc-mq"); const pos = f?.selectionStart; paint(); const g = root.querySelector("#spc-mq"); if (g) { g.focus(); try { g.setSelectionRange(pos ?? keep.length, pos ?? keep.length); } catch { /* fine */ } } }, 250);
  }

  function render(el) {
    root = el;
    el.innerHTML = `<div class="spc">${libTabs("spaces")}<div id="spc-body"></div></div>`;
    el.onclick = onClick;
    el.oninput = onInput;
    el.onkeydown = (e) => {
      if (e.key === "Enter" && e.target.id === "spc-new") { e.preventDefault(); memAdd(); }
    };
    st.open = null; st.space = null;
    paint();
    loadList();
  }

  // A change from outside (a Bot wrote a memory, another screen changed a Space) redraws the screen, but never while Rob is editing
  // a memory or typing in one of its boxes, and a memory event only matters when it is about this Space.
  const busy = () => st.editing != null || !!document.activeElement?.closest?.(".spc-add, .spc-mrow, .spc-search, .k-dialog");
  MB.on("spaces", () => { if (MB.state.view === "spaces" && root?.isConnected && !busy()) reload(); });
  MB.on("memory", (e) => { if (MB.state.view === "spaces" && root?.isConnected && st.open && st.tab === "memory" && (!e || !e.scope || !st.space || e.scope === st.space.scope) && !busy()) loadOne(); });

  MB.spaces = { t, addDialog, libTabs, icon: ICON.space };

  // nav: false: no row in the side menu or in More. Spaces open from the Library (its Files / Spaces tabs) and from "Add to a Space" in a chat's menu; #view=spaces still opens it.
  MB.view({ id: "spaces", title: t("title"), order: 45, group: "main", nav: false, icon: ICON.space, render });
})();
