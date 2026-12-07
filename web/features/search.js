// Feature: Web search. The owner brings their own key (Brave Search, Tavily, Firecrawl or Exa), chooses which one is used,
// and says which Bots may search. Opened from the Apps page (the "Web search" tile). The key goes to the server and is
// never shown again: this page only learns "saved" or "not saved". Every word is in T below (English and Mexican Spanish).
(() => {
  const esc = (x) => MB.esc(x);
  const enc = encodeURIComponent;

  const T = {
    en: {
      title: "Web search", close: "Close", done: "Done",
      sub: "You pay the provider directly.",
      code_free_search_limit: "Free can save one search key. Remove the one you have first, or switch to Pro.",
      wrong: "Something went wrong. Try again.", loading: "Loading…",
      keySaved: "Key saved", noKey: "No key", inUse: "In use", useThis: "Use this one",
      addKey: "Add key", replace: "Replace key", remove: "Remove", save: "Save key", saving: "Saving…", cancel: "Cancel",
      keyFor: "{name} key", keyPh: "Paste your key here", getKey: "Get a key",
      check: "Check each key with one small search before saving",
      freeNote: "Free can save one key. Pro can save all four. To use another, remove the one you have.",
      saved: "Key saved", removed: "Key removed", chosen: "Now using {name}", proLimit: "Free can save one search key.",
      todayH: "Today", todayUse: "Use this key for Today topics and the brief", todayHint: "When a Bot cannot search the web by itself, the server runs a few searches for it with your key.",
      botsH: "Which Bots may search", off: "Off", read: "Read", newBots: "New Bots", botsHint: "Searching only reads the web. Nothing is sent or changed.",
      noStore: "Keys can't be saved yet on this server.",
      p_brave: "Brave Search", p_tavily: "Tavily", p_firecrawl: "Firecrawl", p_exa: "Exa",
      tileSub: "Paste a key", canSearch: "{bot} can search now. Turn on other Bots below.",
    },
    es: {
      title: "Búsqueda web", close: "Cerrar", done: "Listo",
      sub: "Le pagas directamente al proveedor.",
      code_free_search_limit: "Free guarda una clave de búsqueda. Quita la que tienes primero, o cambia a Pro.",
      wrong: "Algo salió mal. Inténtalo de nuevo.", loading: "Cargando…",
      keySaved: "Clave guardada", noKey: "Sin clave", inUse: "En uso", useThis: "Usar esta",
      addKey: "Agregar clave", replace: "Cambiar clave", remove: "Quitar", save: "Guardar clave", saving: "Guardando…", cancel: "Cancelar",
      keyFor: "Clave de {name}", keyPh: "Pega tu clave aquí", getKey: "Obtener una clave",
      check: "Revisar cada clave con una búsqueda pequeña antes de guardarla",
      freeNote: "Free guarda una clave. Pro guarda las cuatro. Para usar otra, quita la que tienes.",
      saved: "Clave guardada", removed: "Clave quitada", chosen: "Ahora se usa {name}", proLimit: "Free guarda una clave de búsqueda.",
      todayH: "Hoy", todayUse: "Usar esta clave en los temas de Hoy y en el resumen", todayHint: "Cuando un Bot no puede buscar en la web por sí solo, el servidor hace unas búsquedas por él con tu clave.",
      botsH: "Qué Bots pueden buscar", off: "No", read: "Leer", newBots: "Bots nuevos", botsHint: "Buscar solo lee la web. No se envía ni se cambia nada.",
      noStore: "Todavía no se pueden guardar claves en este servidor.",
      p_brave: "Brave Search", p_tavily: "Tavily", p_firecrawl: "Firecrawl", p_exa: "Exa",
      tileSub: "Pega una clave", canSearch: "{bot} ya puede buscar. Activa a los demás Bots abajo.",
    },
  };
  const lang = () => {
    let l = "";
    try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = (T[lang()][key] ?? T.en[key] ?? key);
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };
  const store = {
    get(k, d) { try { const v = JSON.parse(localStorage.getItem(k)); return v ?? d; } catch { return d; } },
    set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private window */ } },
  };
  const MAG = '<svg class="i" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/></svg>';
  const X = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  let sheet = null; // { el, ret, keys, open: provider id with its field showing, busy, note, ok }
  let data = null; // GET /api/search/providers
  const fail = (err) => (err && err.code && T.en[`code_${err.code}`] ? t(`code_${err.code}`) : (err && err.message) || t("wrong"));
  let access = null; // the websearch plugin's access, or null while it is not added

  const name = (p) => t(`p_${p.id}`) || p.name;

  async function load() {
    try {
      data = await MB.api("GET", "/api/search/providers");
      const pl = await MB.api("GET", "/api/plugins");
      access = (pl.plugins || []).find((p) => p.id === "websearch")?.access || null;
      if (sheet) sheet.note = sheet.note || "";
    } catch (err) { if (sheet) sheet.note = fail(err); }
    if (sheet) draw();
  }

  function provRow(p) {
    const s = sheet;
    const saved = !!p.hasKey;
    const free = data.pro === false;
    const others = data.providers.some((x) => x.hasKey);
    const locked = free && !saved && others;
    const inUse = data.active === p.id;
    const opened = s.open === p.id;
    const status = saved ? `<span class="ws-st ok">${esc(t("keySaved"))}</span>` : `<span class="ws-st">${esc(t("noKey"))}</span>`;
    const use = saved ? (inUse ? `<span class="ws-use">${esc(t("inUse"))}</span>` : `<button type="button" class="mb-btn sm" data-ws="use" data-id="${esc(p.id)}">${esc(t("useThis"))}</button>`) : "";
    const form = opened ? `<form class="ws-form" data-ws-form="${esc(p.id)}" autocomplete="off">
        <label class="mb-field ws-field"><span class="ws-lab">${esc(t("keyFor", { name: name(p) }))}</span><input class="mb-input" name="key" type="password" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="${esc(t("keyPh"))}" aria-label="${esc(t("keyFor", { name: name(p) }))}" data-first /></label>
        <div class="ws-acts"><button class="mb-btn primary sm" ${s.busy ? "disabled" : ""}>${esc(s.busy ? t("saving") : t("save"))}</button>${saved ? `<button type="button" class="mb-btn ghost sm" data-ws="close">${esc(t("cancel"))}</button>` : ""}
        <a class="mb-btn sm ws-link" href="${esc(p.keyPage)}" target="_blank" rel="noopener noreferrer">${esc(t("getKey"))}</a></div></form>` : "";
    const acts = saved && !opened ? `<div class="ws-acts"><button type="button" class="mb-btn sm" data-ws="open" data-id="${esc(p.id)}">${esc(t("replace"))}</button><button type="button" class="mb-btn danger sm" data-ws="remove" data-id="${esc(p.id)}">${esc(t("remove"))}</button></div>`
      : !saved && !opened ? `<div class="ws-acts"><button type="button" class="mb-btn sm" data-ws="open" data-id="${esc(p.id)}" ${locked ? "disabled" : ""}>${esc(t("addKey"))}</button><a class="mb-btn sm ws-link" href="${esc(p.keyPage)}" target="_blank" rel="noopener noreferrer">${esc(t("getKey"))}</a></div>` : "";
    return `<div class="ws-prov${inUse ? " on" : ""}" data-prov="${esc(p.id)}"><div class="ws-top"><span class="ws-name">${esc(name(p))}</span>${status}<span class="grow"></span>${use}</div>${acts}${form}</div>`;
  }

  function botsBlock() {
    if (!access) return "";
    const bots = MB.bots();
    const lvl = (id) => { const l = access[id] ?? (id === "*" ? "none" : access["*"] ?? "none"); return l === "read" || l === "draft" || l === "change" ? "read" : ""; };
    const seg = (id) => `<div class="mb-seg ws-seg" role="radiogroup" aria-label="${esc(t("botsH"))}">${[["", t("off")], ["read", t("read")]].map(([v, w]) => `<button type="button" role="radio" aria-checked="${lvl(id) === v}" class="${lvl(id) === v ? "on" : ""}" data-ws="level" data-who="${esc(id)}" data-level="${v}">${esc(w)}</button>`).join("")}</div>`;
    const rows = bots.map((b) => `<div class="ws-bot"><span class="ws-who">${MB.avatarP(b, 24, { identity: true })}<span class="st-cut">${esc(b.name)}</span></span>${seg(b.id)}</div>`).join("");
    return `<section class="ws-sec"><h4 class="ws-h">${esc(t("botsH"))}</h4><p class="mb-hint">${esc(t("botsHint"))}</p>${rows}<div class="ws-bot"><span class="ws-who"><span class="ws-plus" aria-hidden="true">+</span><span>${esc(t("newBots"))}</span></span>${seg("*")}</div></section>`;
  }

  function draw() {
    if (!sheet) return;
    const box = sheet.el.querySelector(".ws-sheet");
    // Keep what was typed (never saved anywhere, only kept while the sheet redraws).
    const typed = box.querySelector("input[name=key]");
    const keep = typed ? { id: typed.closest("form").dataset.wsForm, v: typed.value } : null;
    const hadFocus = document.activeElement && box.contains(document.activeElement) ? document.activeElement : null;
    const head = `<div class="modal-head ap-head"><span class="ap-mark letter ws-mark" style="--s:40px" aria-hidden="true">${MAG}</span>
      <div class="ap-ht"><h3 id="ws-title">${esc(t("title"))}</h3></div>
      <button type="button" class="modal-close icon-btn" data-ws="x" title="${esc(t("close"))}" aria-label="${esc(t("close"))}">${X}</button></div>`;
    let body;
    if (!data) {
      body = `<p class="mb-hint">${esc(sheet.note || t("loading"))}</p>`;
    } else {
      const any = data.providers.some((p) => p.hasKey);
      const free = data.pro === false;
      body = `${sheet.note ? `<p class="st-error ws-note" role="alert">${esc(sheet.note)}</p>` : ""}
        ${sheet.info && any ? `<p class="mb-hint ws-info" role="status">${esc(sheet.info)}</p>` : ""}
        <p class="ws-sub">${esc(t("sub"))} ${MB.learn("vectocrawl-keys")}</p>
        ${data.storeReady === false ? `<p class="st-error" role="alert">${esc(t("noStore"))}</p>` : ""}
        <section class="ws-sec ws-list">${data.providers.map(provRow).join("")}</section>
        <label class="ws-check"><input type="checkbox" data-ws="check" ${store.get("mb-ws-check", true) ? "checked" : ""} /><span>${esc(t("check"))}</span></label>
        ${free ? `<p class="mb-hint">${esc(t("freeNote"))}</p>` : ""}
        ${any ? `<section class="ws-sec"><h4 class="ws-h">${esc(t("todayH"))}</h4><label class="ws-check"><input type="checkbox" data-ws="feed" ${data.feedUse ? "checked" : ""} /><span>${esc(t("todayUse"))}</span></label><p class="mb-hint">${esc(t("todayHint"))}</p></section>` : ""}
        ${any ? botsBlock() : ""}`;
    }
    box.innerHTML = `${head}<div class="modal-body ap-body ws-body">${body}</div><div class="modal-foot ap-foot"><span class="spacer"></span><button type="button" class="mb-btn${sheet.open ? "" : " primary"}" data-ws="x">${esc(t("done"))}</button></div>`;
    MB.hints?.(box);
    if (keep) { const i = box.querySelector(`[data-ws-form="${CSS.escape(keep.id)}"] input[name=key]`); if (i) i.value = keep.v; }
    if (hadFocus) {
      const sel = ["data-ws", "data-id", "data-who", "data-level", "name"].filter((a) => hadFocus.hasAttribute(a)).map((a) => `[${a}="${CSS.escape(hadFocus.getAttribute(a))}"]`).join("");
      (sel && box.querySelector(`${hadFocus.tagName}${sel}`) || box).focus?.();
    }
  }

  async function act(fn, ok, after) {
    if (!sheet || sheet.busy) return;
    sheet.busy = true; sheet.note = ""; draw();
    try { const r = await fn(); if (r && r.providers) data = r; if (ok) MB.toast?.(ok(r)); if (after) after(r); }
    catch (err) { sheet.note = fail(err); }
    sheet.busy = false;
    try { const pl = await MB.api("GET", "/api/plugins"); access = (pl.plugins || []).find((p) => p.id === "websearch")?.access || null; } catch { /* keep */ }
    draw();
  }

  function open(ret) {
    close(false);
    const el = document.createElement("div");
    el.className = "modal-backdrop ap-back ws-back";
    el.innerHTML = `<div class="modal ap-sheet ws-sheet" tabindex="-1" role="dialog" aria-modal="true" aria-labelledby="ws-title"></div>`;
    document.body.appendChild(el);
    sheet = { el, ret: ret || document.activeElement, open: null, busy: false, note: "" };
    el.addEventListener("mousedown", (e) => { if (e.target === el) close(); });
    el.addEventListener("click", onClick);
    el.addEventListener("submit", onSubmit);
    el.addEventListener("change", onChange);
    sheet.keys = (e) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); return close(); }
      if (e.key !== "Tab") return;
      e.stopPropagation();
      const f = [...el.querySelectorAll("button, input, select, a[href]")].filter((x) => !x.disabled && x.offsetParent);
      if (!f.length) return;
      if (e.shiftKey && document.activeElement === f[0]) { e.preventDefault(); f[f.length - 1].focus(); }
      else if (!e.shiftKey && document.activeElement === f[f.length - 1]) { e.preventDefault(); f[0].focus(); }
      else if (!el.contains(document.activeElement)) { e.preventDefault(); f[0].focus(); }
    };
    addEventListener("keydown", sheet.keys, true);
    draw();
    load().then(() => {
      // Nothing saved yet: the first provider's field is ready to paste into.
      if (sheet && data && !data.providers.some((p) => p.hasKey) && !sheet.open) { sheet.open = data.providers[0]?.id || null; draw(); }
    });
    el.querySelector(".modal-close")?.focus();
  }

  function close(back = true) {
    if (!sheet) return;
    const { el, ret } = sheet;
    removeEventListener("keydown", sheet.keys, true);
    sheet = null;
    el.remove();
    if (back) ret?.focus?.();
  }

  function onClick(e) {
    const b = e.target.closest("[data-ws]");
    if (!b || !sheet) return;
    const a = b.dataset.ws, id = b.dataset.id;
    if (a === "x") return close();
    if (a === "open") { sheet.open = id; sheet.note = ""; draw(); sheet.el.querySelector("[data-first]")?.focus(); return; }
    if (a === "close") { sheet.open = null; draw(); return; }
    if (a === "use") return act(() => MB.api("POST", "/api/search/provider", { provider: id }), (r) => t("chosen", { name: name(r.providers.find((p) => p.id === id) || { id }) }));
    if (a === "remove") { sheet.open = null; sheet.info = ""; return act(() => MB.api("DELETE", `/api/search/providers/${enc(id)}/key`), () => t("removed")); }
    if (a === "level") {
      const who = b.dataset.who, level = b.dataset.level;
      const next = { ...(access || {}) };
      if (who === "*") next["*"] = level || "none";
      else next[who] = level || "none";
      return act(() => MB.api("PATCH", "/api/plugins/websearch", { access: next }));
    }
  }

  function onChange(e) {
    const c = e.target.closest("[data-ws]");
    if (!c || !sheet) return;
    if (c.dataset.ws === "check") store.set("mb-ws-check", c.checked);
    if (c.dataset.ws === "feed") act(async () => { await MB.api("PUT", "/api/settings", { feed_use_search_key: c.checked ? "1" : "0" }); return MB.api("GET", "/api/search/providers"); });
  }

  function onSubmit(e) {
    const f = e.target.closest("[data-ws-form]");
    if (!f || !sheet) return;
    e.preventDefault();
    const id = f.dataset.wsForm, input = f.elements.key;
    const key = (input.value || "").trim();
    if (!key) { sheet.note = t("keyPh"); draw(); return; }
    const validate = sheet.el.querySelector("[data-ws=check]")?.checked !== false;
    input.value = ""; // never kept on this page
    sheet.open = id;
    act(async () => {
      const r = await MB.api("PUT", `/api/search/providers/${enc(id)}/key`, { key, validate });
      sheet.open = null;
      return r;
    }, null, (r) => {
      // The server turns on the main Bot at Read with the first key and says which one it was.
      const nm = r && (r.turnedOnFor || r.botName);
      if (nm) sheet.info = t("canSearch", { bot: nm });
    });
  }

  MB.openWebSearch = open;
  MB.on?.("plugins", () => { if (sheet) load(); });
})();
