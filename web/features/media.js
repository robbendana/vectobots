// VectoBots feature: Voice, music and media (extra keys). A section of the Apps page.
// One row per service (ElevenLabs, Fish Audio, Lyria, Higgsfield, Seedance): paste a key, remove it, and see the
// day's spend with an optional daily limit. The page never sees a key after it is saved: the server only says
// "a key is saved". Every Bot generation asks first and shows the price (that card is in the Bot's chat).
// Every user-visible string is in T below (English and Mexican Spanish).
(() => {
  if (typeof MB === "undefined" || !MB.settingsTab) return;
  const esc = (x) => MB.esc(x);
  const enc = encodeURIComponent;

  const T = {
    en: {
      title: "Voice, music and media",
      lead: "Every generation asks you first and shows the price.",
      wrong: "Something went wrong. Try again.",
      checkOk: "The key works.", checkBad: "The service did not accept this key.", checkNone: "This key cannot be checked without a paid request.",
      code_pro_media: "Voice, music and media are part of Pro.",
      loading: "Loading...",
      didntLoad: "That didn't load",
      pro: "Extra keys are part of Pro",
      proSub: "Pro lets Bots make voice, music, images and video with your own accounts.",
      keySaved: "Key saved",
      noKey: "No key",
      paste: "Paste the key",
      keyFor: "Key for {name}",
      saveKey: "Save key",
      remove: "Remove",
      removeX: "Remove the key for {name}",
      check: "Check",
      checking: "Checking...",
      saving: "Saving…",
      toast_removed: "Key removed",
      toast_cap: "Limit saved",
      today: "{usd} today", todayAbout: "about {usd} today", notTried: "Not tried yet", addKey: "Add key", getKey: "Get a key", cancel: "Cancel",
      todaySub: "Counted from what Bots made through VectoBots.",
      limit: "Daily limit",
      limitHint: "In dollars. Leave empty for no limit. A Bot's request over the limit is refused without asking you.",
      limitPh: "No limit",
      saveLimit: "Save",
      prices: "Prices shown on the approval cards come from the services' own price lists of {date}. They can change.",
      botsOff: "Nobody can use this yet. Switch it on for a Bot in the Apps list, under Voice, music and media.",
      botsOn: "{n} Bot(s) can use it.",
      svcElevenlabs: "Voice", svcFishaudio: "Voice", svcLyria: "Music", svcHiggsfield: "Images and video", svcSeedance: "Video",
      summaryNone: "Add a key so Bots can make voice, music and video",
      summarySome: "{n} connected",
      summaryPro: "Part of Pro",
    },
    es: {
      title: "Voz, música y medios",
      lead: "Cada creación te pregunta primero y te muestra el precio.",
      checkOk: "La clave funciona.", checkBad: "El servicio no aceptó esta clave.", checkNone: "Esta clave no se puede revisar sin una solicitud de pago.",
      code_pro_media: "La voz, la música y los medios son parte de Pro.",
      wrong: "Algo salió mal. Inténtalo de nuevo.",
      loading: "Cargando...",
      didntLoad: "No se pudo cargar",
      pro: "Las claves extra son parte de Pro",
      proSub: "Pro permite que los Bots creen voz, música, imágenes y video con tus propias cuentas.",
      keySaved: "Clave guardada",
      noKey: "Sin clave",
      paste: "Pega la clave",
      keyFor: "Clave de {name}",
      saveKey: "Guardar clave",
      remove: "Quitar",
      removeX: "Quitar la clave de {name}",
      check: "Probar",
      checking: "Probando...",
      saving: "Guardando…",
      toast_removed: "Clave quitada",
      toast_cap: "Límite guardado",
      today: "{usd} hoy", todayAbout: "unos {usd} hoy", notTried: "Aún sin probar", addKey: "Agregar clave", getKey: "Obtener una clave", cancel: "Cancelar",
      todaySub: "Se cuenta lo que los Bots crearon con VectoBots.",
      limit: "Límite diario",
      limitHint: "En dólares. Déjalo vacío para no poner límite. Si un Bot pide más del límite, se rechaza sin preguntarte.",
      limitPh: "Sin límite",
      saveLimit: "Guardar",
      prices: "Los precios de las tarjetas de aprobación vienen de las listas de precios de cada servicio del {date}. Pueden cambiar.",
      botsOff: "Nadie puede usarlo todavía. Actívalo para un Bot en la lista de Apps, en Voz, música y medios.",
      botsOn: "{n} Bot(s) pueden usarlo.",
      svcElevenlabs: "Voz", svcFishaudio: "Voz", svcLyria: "Música", svcHiggsfield: "Imágenes y video", svcSeedance: "Video",
      summaryNone: "Agrega una clave para que los Bots creen voz, música y video",
      summarySome: "{n} conectados",
      summaryPro: "Parte de Pro",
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
  const fail = (err) => (err && err.code && T.en[`code_${err.code}`] ? t(`code_${err.code}`) : (err && err.message) || t("wrong"));
  const usd = (n) => `$${Number(n || 0).toFixed(2)}`;

  // "2026-11-22" reads "Nov 22, 2026" (never the number form).
  const niceDate = (d) => {
    const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(d || ""));
    if (!m) return String(d || "");
    try { return new Date(Date.UTC(+m[1], +m[2] - 1, +m[3])).toLocaleDateString(lang() === "es" ? "es-MX" : "en-US", { month: "short", day: "numeric", year: "numeric", timeZone: "UTC" }); } catch { return String(d); }
  };

  let data = null;
  let error = "";
  let host = null;
  let busy = false;
  let checking = "";
  let openId = ""; // the row whose key field is showing (it shows nothing until "Add key" is tapped, like the search sheet)
  // Where each service gives out its key. A server answer with `keyPage` wins.
  const KEY_PAGES = { elevenlabs: "https://elevenlabs.io/app/settings/api-keys", fishaudio: "https://fish.audio/go-api/api-keys", lyria: "https://aistudio.google.com/apikey", higgsfield: "https://console.higgsfield.ai", seedance: "https://console.byteplus.com/ark/apiKey" };
  const notes = {}; // a small line under a row: the result of "Check", or why a save failed

  async function load() {
    try { data = await MB.api("GET", "/api/media"); error = ""; } catch (err) { error = fail(err); }
    draw();
  }

  async function act(fn, ok) {
    if (busy) return;
    busy = true;
    try { data = await fn(); error = ""; if (ok) MB.toast(ok); } catch (err) { error = fail(err); }
    busy = false;
    draw();
  }

  // The row says "Key saved" in green, so there is no toast. A failed save keeps the field open with what was typed.
  async function saveKey(id, key) {
    if (busy) return;
    busy = true;
    const btn = host?.querySelector(`[data-save="${CSS.escape(id)}"] button.primary`);
    if (btn) { btn.disabled = true; btn.textContent = t("saving"); }
    let kept = null;
    try { data = await MB.api("POST", `/api/media/${enc(id)}/key`, { key }); error = ""; openId = ""; } catch (err) { notes[id] = fail(err); kept = key; }
    busy = false;
    draw();
    if (kept !== null) {
      const input = host?.querySelector(`[data-save="${CSS.escape(id)}"] input[name=key]`);
      if (input) { input.value = kept; input.focus(); }
    }
  }

  function row(s) {
    const pro = data.pro;
    const label = t("svc" + s.id[0].toUpperCase() + s.id.slice(1));
    const state = s.hasKey ? t("keySaved") : t("noKey");
    const note = notes[s.id] ? `<div class="mb-hint md-note" role="status">${esc(notes[s.id])}</div>` : "";
    let acts;
    if (s.hasKey) {
      acts = `${s.checkable ? `<button type="button" class="mb-btn sm" data-check="${esc(s.id)}" ${checking === s.id ? "disabled" : ""}>${esc(checking === s.id ? t("checking") : t("check"))}</button>` : ""}
        <button type="button" class="mb-btn danger sm" data-remove="${esc(s.id)}" aria-label="${esc(t("removeX", { name: s.name }))}">${esc(t("remove"))}</button>`;
    } else if (openId === s.id) {
      const page = s.keyPage || KEY_PAGES[s.id];
      acts = `<form class="md-form" data-save="${esc(s.id)}" autocomplete="off">
        <input class="mb-input md-key" name="key" type="password" autocomplete="off" spellcheck="false" placeholder="${esc(t("paste"))}" aria-label="${esc(t("keyFor", { name: s.name }))}" data-first />
        <button class="mb-btn primary">${esc(t("saveKey"))}</button>
        <button type="button" class="mb-btn ghost" data-cancel="${esc(s.id)}">${esc(t("cancel"))}</button></form>
        ${page ? `<a class="mb-btn sm md-link" href="${esc(page)}" target="_blank" rel="noopener noreferrer">${esc(t("getKey"))}</a>` : ""}`;
    } else {
      const page = s.keyPage || KEY_PAGES[s.id];
      acts = `<button type="button" class="mb-btn sm" data-open="${esc(s.id)}" ${pro ? "" : "disabled"}>${esc(t("addKey"))}</button>${page ? `<a class="mb-btn sm md-link" href="${esc(page)}" target="_blank" rel="noopener noreferrer">${esc(t("getKey"))}</a>` : ""}`;
    }
    return `<div class="md-row">
      <div class="md-head"><span class="md-name"><b class="md-b">${esc(s.name)}</b><span class="mb-sub"> · ${esc(label)}</span></span>
        <span class="md-states">${s.tried === false ? `<span class="mb-chip md-tried">${esc(t("notTried"))}</span>` : ""}<span class="md-state${s.hasKey ? " on" : ""}">${esc(state)}</span></span></div>
      <div class="mb-hint md-help">${esc(s.keyHelp)}</div>
      <div class="md-acts">${acts}</div>${note}</div>`;
  }

  function draw() {
    if (!host || !host.isConnected) return;
    if (!data) { host.innerHTML = `<div class="md">${error ? `<div class="mb-empty">${esc(t("didntLoad"))}: ${esc(error)}</div>` : `<div class="mb-hint">${esc(t("loading"))}</div>`}</div>`; return; }
    const proBanner = data.pro ? "" : `<div class="md-pro" role="status"><b>${esc(t("pro"))}</b><span class="mb-sub">${esc(t("proSub"))}</span></div>`;
    const bots = data.added ? `<div class="mb-hint">${esc(data.bots ? t("botsOn", { n: data.bots }) : t("botsOff"))}</div>` : "";
    host.innerHTML = `<div class="md">
      <p class="md-lead">${esc(t("lead"))} ${MB.learn("")}</p>
      ${proBanner}
      ${error ? `<div class="md-err" role="alert">${esc(error)}</div>` : ""}
      <div class="d-card md-spend">
        <div class="md-today"><b class="md-big">${esc(t(data.estimate ? "todayAbout" : "today", { usd: usd(data.todayUsd) }))}</b><span class="mb-sub">${esc(t("todaySub"))}</span></div>
        <form class="md-form md-cap" data-cap autocomplete="off">
          <label class="mb-field md-capf"><span class="md-lab">${esc(t("limit"))}</span>
            <input class="mb-input" name="usd" inputmode="decimal" placeholder="${esc(t("limitPh"))}" value="${data.capUsd ? esc(String(data.capUsd)) : ""}" aria-label="${esc(t("limit"))}" /></label>
          <button class="mb-btn">${esc(t("saveLimit"))}</button>
        </form>
        <div class="mb-hint">${esc(t("limitHint"))}</div>
      </div>
      <div class="d-card md-list">${data.services.map(row).join("")}</div>
      ${bots}
      <div class="mb-hint md-fine">${esc(t("prices", { date: niceDate(data.pricesWritten) }))}</div>
    </div>`;
  }

  function wire(el) {
    el.addEventListener("submit", (e) => {
      const f = e.target.closest("form");
      if (!f) return;
      e.preventDefault();
      if (f.dataset.cap !== undefined) {
        const raw = f.elements.usd.value.trim().replace(",", ".");
        return act(() => MB.api("PUT", "/api/media/cap", { usd: raw === "" ? null : raw }), t("toast_cap"));
      }
      const id = f.dataset.save;
      const key = f.elements.key.value.trim();
      if (!id || !key) return;
      delete notes[id];
      return saveKey(id, key);
    });
    el.addEventListener("click", async (e) => {
      const op = e.target.closest("[data-open]");
      if (op) { openId = op.dataset.open; draw(); host.querySelector("[data-first]")?.focus(); return; }
      const cn = e.target.closest("[data-cancel]");
      if (cn) { openId = ""; draw(); return; }
      const rm = e.target.closest("[data-remove]");
      if (rm) { delete notes[rm.dataset.remove]; return act(() => MB.api("DELETE", `/api/media/${enc(rm.dataset.remove)}/key`), t("toast_removed")); }
      const ck = e.target.closest("[data-check]");
      if (ck && !checking) {
        const id = ck.dataset.check;
        checking = id; draw();
        try { const r = await MB.api("POST", `/api/media/${enc(id)}/check`); notes[id] = t(r.ok === true ? "checkOk" : r.ok === false ? "checkBad" : "checkNone"); } catch (err) { notes[id] = fail(err); }
        checking = ""; draw();
      }
    });
  }

  MB.settingsTab({
    id: "media", title: t("title"), order: 48, page: "accounts",
    words: "voice music media image video elevenlabs fish audio lyria higgsfield seedance keys voz música video imagen claves",
    async summary() {
      try {
        const d = await MB.api("GET", "/api/media");
        if (!d.pro) return t("summaryPro");
        const n = d.services.filter((s) => s.hasKey).length;
        return n ? t("summarySome", { n }) : t("summaryNone");
      } catch { return t("summaryNone"); }
    },
    render(el) {
      host = el;
      wire(el);
      draw();
      load();
    },
  });
})();
