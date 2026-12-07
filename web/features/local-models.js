// Local models: the "Local model" choice in Add a plan or key. An address (Ollama by default), an optional key,
// a Test that lists the models with a plain "will it fit in memory" word, and a warning before saving.
// Left out cleanly: remove this file, local-models.css and their two lines in index.html and main.rs; app.js checks MB.localModels first.
(() => {
  const { esc } = MB;

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es". Callers escape vars. ----
  const T = {
    en: {
      title: "Local model", lead: "Use an AI that runs on your own computer or network, like Ollama.",
      warn: "Local models run on your own computer, can be slow, and are often weaker at using tools and files than Claude or GPT. Good for private, simple chats.",
      address: "Address", addressHint: "Ollama is usually http://localhost:11434. Use the address of the computer that runs it.",
      key: "Key (only if the server asks for one)", keySaved: "A key is saved. Leave this empty to keep it.", noKeys: "Saving a key is off until the server has its encryption key.",
      adapter: "Bots speak the Anthropic style. A server that only speaks the OpenAI style needs an Anthropic-compatible adapter in front of it.",
      test: "Test", testing: "Testing...", save: "Save", saving: "Saving...", back: "Back", remove: "Remove", sure: "Remove the local model address?", yes: "Yes, remove", keep: "Keep it",
      found: "Found {n} models", foundOne: "Found 1 model", none: "The server answered, but it has no models yet.",
      fits: "Fits comfortably", tight: "Tight", wont: "Will not fit", unknown: "Size unknown",
      noram: "Couldn't read this computer's memory, so there is no fit check.",
      needAdapter: "This address speaks the OpenAI style. It needs an Anthropic-compatible adapter in front before a Bot can use it.",
      saved: "Local model saved", removed: "Local model removed", typeFirst: "Type the address first.", failed: "That didn't work.",
      switched: "{name} now runs on a local model. It runs on your own computer, can be slow, and is often weaker at using tools and files. Good for private, simple chats.",
      free: "Runs on your own computer. No AI bill.", tile: "Runs on your own computer. No AI bill.",
    },
    es: {
      title: "Modelo local", lead: "Usa una IA que corre en tu propia computadora o red, como Ollama.",
      warn: "Los modelos locales corren en tu propia computadora, pueden ser lentos y suelen usar peor las herramientas y los archivos que Claude o GPT. Sirven para chats privados y sencillos.",
      address: "Dirección", addressHint: "Ollama suele estar en http://localhost:11434. Usa la dirección de la computadora que lo corre.",
      key: "Clave (solo si el servidor la pide)", keySaved: "Hay una clave guardada. Déjalo vacío para conservarla.", noKeys: "Guardar una clave está apagado hasta que el servidor tenga su llave de cifrado.",
      adapter: "Los Bots hablan al estilo de Anthropic. Un servidor que solo habla al estilo de OpenAI necesita un adaptador compatible con Anthropic delante.",
      test: "Probar", testing: "Probando...", save: "Guardar", saving: "Guardando...", back: "Atrás", remove: "Quitar", sure: "¿Quitar la dirección del modelo local?", yes: "Sí, quitar", keep: "Conservar",
      found: "Se encontraron {n} modelos", foundOne: "Se encontró 1 modelo", none: "El servidor respondió, pero aún no tiene modelos.",
      fits: "Cabe con holgura", tight: "Justo", wont: "No cabe", unknown: "Tamaño desconocido",
      noram: "No se pudo leer la memoria de esta computadora, así que no hay revisión de espacio.",
      needAdapter: "Esta dirección habla al estilo de OpenAI. Necesita un adaptador compatible con Anthropic delante para que un Bot la use.",
      saved: "Modelo local guardado", removed: "Modelo local quitado", typeFirst: "Escribe primero la dirección.", failed: "Eso no funcionó.",
      switched: "{name} ahora corre en un modelo local. Corre en tu propia computadora, puede ser lento y suele usar peor las herramientas y los archivos. Sirve para chats privados y sencillos.",
      free: "Corre en tu propia computadora. Sin cobro de IA.", tile: "Corre en tu propia computadora. Sin cobro de IA.",
    },
  };
  const lang = () => { let l = "en"; try { l = MB.lang || document.documentElement.lang || navigator.language || "en"; } catch { /* keep en */ } return /^es/i.test(l) ? "es" : "en"; };
  const t = (k, v) => String(T[lang()][k] ?? T.en[k] ?? k).replace(/\{(\w+)\}/g, (_, n) => (v && v[n] != null ? v[n] : ""));

  const DEFAULT_URL = "http://localhost:11434";
  const st = { url: "", key: "", saved: null, res: null, busy: "", err: "", rm: false, ctx: null };

  // The fit word shows only when the address is this computer (the server sends a verdict only then). Any other address: no word at all.
  const verdict = (m) => (m.verdict ? `<span class="lm-v ${esc(m.verdict)}">${esc(t(m.verdict))}</span>` : "");

  function result() {
    const r = st.res;
    if (!r) return "";
    const n = r.models.length;
    const ramNote = r.thisMachine && !r.ram ? t("noram") : ""; // a sentence only when this computer's memory could not be read
    return `<div class="lm-res" role="status"><div class="lm-found">${esc(n === 0 ? t("none") : n === 1 ? t("foundOne") : t("found", { n }))}</div>
      ${n ? `<ul class="lm-list">${r.models.map((m) => `<li><span class="lm-m">${esc(m.label)}</span>${verdict(m)}</li>`).join("")}</ul>` : ""}
      ${ramNote ? `<div class="lm-note">${esc(ramNote)}</div>` : ""}${r.needsAdapter ? `<div class="lm-note lm-adapter">${esc(t("needAdapter"))}</div>` : ""}</div>`;
  }

  function draw(body) {
    const keep = document.activeElement?.id;
    body.innerHTML = `<button type="button" class="mb-btn ghost aia-back" data-lm="back">${esc(t("back"))}</button>
      <p class="aia-lead">${esc(t("lead"))}</p>
      <div class="lm-warn" role="note">${esc(t("warn"))}</div>
      <label class="aia-field"><span>${esc(t("address"))}</span><input id="lm-url" class="mb-input" type="url" inputmode="url" autocomplete="off" autocapitalize="off" spellcheck="false" value="${esc(st.url)}" /></label>
      <div class="lm-hint">${esc(t("addressHint"))}</div>
      <label class="aia-field"><span>${esc(t("key"))}</span><input id="lm-key" class="mb-input" type="password" autocomplete="off" autocapitalize="off" spellcheck="false" value="${esc(st.key)}" ${st.saved && st.saved.keysInApp === false ? "disabled" : ""} /></label>
      <div class="lm-hint">${esc(st.saved?.keysInApp === false ? t("noKeys") : st.saved?.hasKey ? t("keySaved") : t("adapter"))}</div>
      ${result()}
      <div class="aia-err" id="lm-err" role="alert" ${st.err ? "" : "hidden"}>${esc(st.err)}</div>
      <div class="lm-acts"><button type="button" class="mb-btn" data-lm="test" ${st.busy ? "disabled" : ""}>${esc(st.busy === "test" ? t("testing") : t("test"))}</button>
        <button type="button" class="mb-btn primary" data-lm="save" ${st.busy ? "disabled" : ""}>${esc(st.busy === "save" ? t("saving") : t("save"))}</button></div>
      ${st.saved?.url ? (st.rm
        ? `<div class="aia-rm" role="alert"><span>${esc(t("sure"))}</span><span class="aia-rm-b"><button type="button" class="mb-btn danger" data-lm="rm-yes">${esc(t("yes"))}</button><button type="button" class="mb-btn" data-lm="rm-no">${esc(t("keep"))}</button></span></div>`
        : `<button type="button" class="mb-btn ghost aia-rmbtn" data-lm="rm">${esc(t("remove"))}</button>`) : ""}`;
    (keep && body.querySelector(`#${keep}`) || body.querySelector("#lm-url"))?.focus({ preventScroll: true });
  }

  async function mount(body, ctx) {
    Object.assign(st, { url: DEFAULT_URL, key: "", res: null, busy: "", err: "", rm: false, ctx });
    draw(body);
    try {
      st.saved = await MB.api("GET", "/api/providers/local");
      if (st.saved.url) st.url = st.saved.url;
    } catch { st.saved = null; }
    draw(body);
    const read = () => { st.url = body.querySelector("#lm-url")?.value.trim() || ""; st.key = body.querySelector("#lm-key")?.value || ""; };
    const fail = (err) => { st.err = err?.message || t("failed"); };
    body.onclick = async (e) => {
      const a = e.target.closest("[data-lm]")?.dataset.lm;
      if (!a || st.busy) return;
      read();
      if (a === "back") return ctx.back();
      if (a === "rm") { st.rm = true; return draw(body); }
      if (a === "rm-no") { st.rm = false; return draw(body); }
      if (a === "test" || a === "save") {
        if (!st.url) { st.err = t("typeFirst"); return draw(body); }
        st.busy = a; st.err = ""; draw(body);
        try {
          if (a === "test") st.res = await MB.api("POST", "/api/providers/local/test", { url: st.url, ...(st.key ? { key: st.key } : {}) });
          else {
            const r = await MB.api("PUT", "/api/providers/local", { url: st.url, ...(st.key ? { key: st.key } : {}) });
            st.key = ""; st.busy = "";
            // Read the model list now, so Bots can pick one. A failed test does not undo the save.
            try { const tr = await MB.api("POST", "/api/providers/local/test", {}); st.res = tr; } catch { /* the address is saved; the list can be tested again */ }
            const fresh = await MB.api("GET", "/api/providers").catch(() => r.providers);
            return ctx.saved({ providers: fresh }, t("saved"));
          }
        } catch (err) { fail(err); }
        st.busy = ""; draw(body);
      }
      if (a === "rm-yes") {
        st.busy = "rm";
        try { const r = await MB.api("DELETE", "/api/providers/local"); st.busy = ""; return ctx.saved(r, t("removed")); }
        catch (err) { fail(err); st.rm = false; st.busy = ""; draw(body); }
      }
    };
    body.onkeydown = (e) => { if (e.key === "Enter" && e.target.matches("#lm-url, #lm-key")) { e.preventDefault(); body.querySelector("[data-lm=test]")?.click(); } };
  }

  // The warning, once, when a Bot is switched to the local model. Kept per browser; if storage is blocked it shows each time.
  function warnOnce(providerId, botName) {
    const p = (MB.provider && MB.provider(providerId)) || (MB.providers && MB.providers().find((x) => x.id === providerId));
    if (!p || !p.local) return;
    let seen = false;
    try { seen = localStorage.getItem("lm-warned") === "1"; localStorage.setItem("lm-warned", "1"); } catch { /* show it */ }
    if (!seen) MB.toast(t("switched", { name: botName || "" }), { ms: 12000 });
  }

  MB.localModels = { mount, warnOnce, t };
})();
