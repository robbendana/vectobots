// Settings > AI > VectoCrawl (web search and site reading): lets every Bot look things up online. Free engines work with no key.
// Optional keys are written once and never shown again. All words go through t() (English + Spanish).
(() => {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const T = {
    en: {
      title: "VectoCrawl", lead: "VectoCrawl lets your Bots look things up online so their answers are current. It works with no account. Add a key only if you want better results.",
      on: "On", off: "Off", sumOn: "On, free search", sumKeys: "On, {n} extra service(s)", sumOff: "Off",
      switchT: "Let Bots use VectoCrawl", switchD: "Lets Bots look things up online.",
      freeT: "Free search", freeD: "Works with no account.",
      ownT: "Your own search server", ownD: "Optional. The address of your own SearXNG server.", ownPh: "https://search.example.com",
      keysT: "Better results (optional keys)", keysD: "Optional. Keys are stored safely and never shown again. The service bills you.",
      brave: "Brave Search", braveD: "About $5 per 1,000 searches.",
      tavily: "Tavily", tavilyD: "Made for AI. 1,000 free searches a month.",
      exa: "Exa", exaD: "Finds pages by meaning. Small free credit each month.",
      firecrawl: "Firecrawl", firecrawlD: "Paid plan from about $16 a month.",
      jina: "Jina Reader key", jinaD: "Raises the free page-reading limit.",
      proxy: "Recommended: IPRoyal proxy", proxyD: "About $6 to $7 per GB, paid to IPRoyal.",
      proxyPh: "http://user:password@host:port",
      pxUser: "Username", pxPass: "Password", pxHost: "Host", pxPort: "Port", pxHostPh: "geo.iproyal.com", pxPortPh: "12321",
      pxHint: "Copy these four from your IPRoyal account.", pxMissing: "Fill in the username, password, host and port.", pxBadPort: "The port is a number, like 12321.",
      keyPh: "Paste the key", save: "Save", remove: "Remove", saved: "Saved", set: "Added", notSet: "Not added", fromServer: "Set on the server",
      capT: "Daily limit for paid keys", capD: "Today: {n} used.",
      noKeys: "Keys can't be saved on this server yet.", wrong: "Something went wrong. Try again.", saveAddr: "Save address", addrSaved: "Address saved",
      lastT: "Last resort: the Bot's browser", lastD: "For sign-ins and pages that need clicks. Costs much more.",
    },
    es: {
      title: "VectoCrawl", lead: "VectoCrawl deja que tus Bots busquen información en internet para que sus respuestas estén al día. Funciona sin cuenta. Agrega una clave solo si quieres mejores resultados.",
      on: "Activada", off: "Desactivada", sumOn: "Activada, búsqueda gratis", sumKeys: "Activada, {n} servicio(s) extra", sumOff: "Desactivada",
      switchT: "Dejar que los Bots usen VectoCrawl", switchD: "Deja que los Bots busquen en internet.",
      freeT: "Búsqueda gratis", freeD: "Funciona sin cuenta.",
      ownT: "Tu propio servidor de búsqueda", ownD: "Opcional. La dirección de tu propio servidor SearXNG.", ownPh: "https://busqueda.ejemplo.com",
      keysT: "Mejores resultados (claves opcionales)", keysD: "Opcional. Las claves se guardan de forma segura y nunca se vuelven a mostrar. El servicio te cobra a ti.",
      brave: "Brave Search", braveD: "Unos $5 por 1,000 búsquedas.",
      tavily: "Tavily", tavilyD: "Hecho para IA. 1,000 búsquedas gratis al mes.",
      exa: "Exa", exaD: "Encuentra páginas por significado. Pequeño crédito gratis al mes.",
      firecrawl: "Firecrawl", firecrawlD: "Plan de pago desde unos $16 al mes.",
      jina: "Clave de Jina Reader", jinaD: "Sube el límite gratis de lectura de páginas.",
      proxy: "Recomendado: proxy de IPRoyal", proxyD: "Unos $6 a $7 por GB, que le pagas a IPRoyal.",
      proxyPh: "http://usuario:contraseña@servidor:puerto",
      pxUser: "Usuario", pxPass: "Contraseña", pxHost: "Servidor", pxPort: "Puerto", pxHostPh: "geo.iproyal.com", pxPortPh: "12321",
      pxHint: "Cópialos de tu cuenta de IPRoyal.", pxMissing: "Llena el usuario, la contraseña, el servidor y el puerto.", pxBadPort: "El puerto es un número, como 12321.",
      keyPh: "Pega la clave", save: "Guardar", remove: "Quitar", saved: "Guardada", set: "Agregada", notSet: "Sin agregar", fromServer: "Configurada en el servidor",
      capT: "Límite diario para claves de pago", capD: "Hoy: {n} usadas.",
      noKeys: "Todavía no se pueden guardar claves en este servidor.", wrong: "Algo salió mal. Inténtalo de nuevo.", saveAddr: "Guardar dirección", addrSaved: "Dirección guardada",
      lastT: "Último recurso: el navegador del Bot", lastD: "Para inicios de sesión y páginas que necesitan clics. Cuesta mucho más.",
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
  const fail = (err) => (err && err.message) || t("wrong");
  const sw = (on, attrs, label) => `<button type="button" class="switch ${on ? "on" : ""}" role="switch" aria-checked="${!!on}" aria-label="${esc(label)}" ${attrs}><span></span></button>`;
  const ENGINES = ["brave", "proxy", "tavily", "exa", "firecrawl", "jina"];

  MB.settingsTab({
    id: "web-search", title: t("title"), heading: t("title"), order: 20, page: "ai",
    words: "vectocrawl crawl web search internet brave tavily exa firecrawl searxng social research busqueda internet",
    lead: t("lead"),
    async summary() {
      const s = await MB.api("GET", "/api/web/settings");
      if (!s.enabled) return t("sumOff");
      const n = s.keys.filter((k) => k.set).length;
      return n ? t("sumKeys", { n }) : t("sumOn");
    },
    async render(el) {
      let note = "";
      const PRICED = { brave: 1, tavily: 1, exa: 1, firecrawl: 1, proxy: 1 };
      const draw = async () => {
        let s;
        try { s = await MB.api("GET", "/api/web/settings"); } catch (err) { el.innerHTML = `<div class="st-warn" role="alert">${esc(fail(err))}</div>`; return; }
        // The proxy is four plain boxes; the address the server stores is built from them (user and password are escaped, so any characters work).
        const proxyFields = (on) => {
          const f = (name, label, ph, type, mode) => `<label class="mb-field"><span class="mb-sub">${esc(t(label))}</span><input type="${type}" ${mode ? `inputmode="${mode}"` : ""} autocomplete="off" autocapitalize="off" spellcheck="false" data-px="${name}" placeholder="${esc(ph)}" aria-label="${esc(t(label))}" ${on ? "" : "disabled"} /></label>`;
          return `<div class="mb-fields px-fields">${f("user", "pxUser", "", "text")}${f("pass", "pxPass", "", "password")}${f("host", "pxHost", t("pxHostPh"), "text")}${f("port", "pxPort", t("pxPortPh"), "text", "numeric")}</div>`;
        };
        const keyRow = (id) => {
          const k = s.keys.find((x) => x.id === id) || {};
          if (id === "proxy" && !k.set) {
            return `<div class="px-block"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t(id))}</div><div class="mb-sub">${esc(t("proxyD"))}</div><div class="mb-sub">${esc(t("pxHint"))}</div>${MB.learn("vectocrawl-proxy")}</div>
              <div class="s-acts"><span class="mb-chip">${esc(t("notSet"))}</span></div></div>
              ${proxyFields(s.keys_in_app)}<div class="px-save"><button class="mb-btn sm" data-keysave="proxy" ${s.keys_in_app ? "" : "disabled"}>${esc(t("save"))}</button></div></div>`;
          }
          return `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t(id))}</div>${PRICED[id] ? `<div class="mb-sub">${esc(t(id + "D"))}</div>` : ""}${id === "proxy" ? MB.learn("vectocrawl-proxy") : ""}
            ${k.set || id === "proxy" ? "" : `<label class="mb-field"><input type="password" autocomplete="off" data-keyin="${id}" placeholder="${esc(t("keyPh"))}" aria-label="${esc(t(id))}" ${s.keys_in_app ? "" : "disabled"} /></label>`}</div>
            <div class="s-acts"><span class="mb-chip ${k.set ? "ok" : ""}">${esc(k.set ? (k.server ? t("fromServer") : t("set")) : t("notSet"))}</span>
            ${k.set ? (k.server ? "" : `<button class="mb-btn sm" data-keyrm="${id}">${esc(t("remove"))}</button>`) : `<button class="mb-btn sm" data-keysave="${id}" ${s.keys_in_app ? "" : "disabled"}>${esc(t("save"))}</button>`}</div></div>`;
        };
        el.innerHTML = `
          ${note ? `<div class="st-warn" role="status">${esc(note)}</div>` : ""}
          <div class="d-card">
            <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("switchT"))}</div>${MB.learn("vectocrawl")}</div>
              <div class="s-acts">${sw(s.enabled, "data-on", t("switchT"))}</div></div>
            <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("ownT"))}</div>
              <label class="mb-field"><input type="url" inputmode="url" autocomplete="off" autocapitalize="off" spellcheck="false" data-own value="${esc(s.searxng)}" placeholder="${esc(t("ownPh"))}" aria-label="${esc(t("ownT"))}" /></label></div>
              <div class="s-acts"><button class="mb-btn sm" data-ownsave>${esc(t("saveAddr"))}</button></div></div>
          </div>
          <div class="d-card">
            <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("keysT"))}</div>${s.keys_in_app ? "" : `<div class="mb-sub">${esc(t("noKeys"))}</div>`}${MB.learn("vectocrawl-keys")}</div></div>
            ${ENGINES.map(keyRow).join("")}
            <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("capT"))}</div><div class="mb-sub">${esc(t("capD", { n: s.paid_today }))}</div></div>
              <div class="s-acts"><input type="number" min="0" max="10000" class="mb-input" style="width:5.5rem" data-cap value="${esc(s.cap_paid)}" aria-label="${esc(t("capT"))}" /></div></div>
          </div>
          <div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("lastT"))}</div><div class="mb-sub">${esc(t("lastD"))}</div>${MB.learn("vectocrawl-browser")}</div></div></div>`;
        const put = async (method, path, body, msg) => {
          try { await MB.api(method, path, body); note = msg || ""; } catch (err) { note = fail(err); }
          draw();
        };
        el.querySelector("[data-on]").onclick = () => put("PUT", "/api/web/settings", { enabled: !s.enabled });
        el.querySelector("[data-ownsave]").onclick = () => put("PUT", "/api/web/settings", { searxng: el.querySelector("[data-own]").value }, t("addrSaved"));
        el.querySelector("[data-cap]").onchange = (e) => put("PUT", "/api/web/settings", { cap_paid: parseInt(e.target.value || "0", 10) });
        el.querySelectorAll("[data-keysave]").forEach((b) => {
          b.onclick = () => {
            const id = b.dataset.keysave;
            let v;
            if (id === "proxy") {
              const g = (n) => (el.querySelector(`[data-px="${n}"]`).value || "").trim();
              let host = g("host").replace(/^[a-z]+:\/\//i, "").replace(/\/.*$/, "");
              let port = g("port");
              const m = /^(.*):(\d+)$/.exec(host); // "host:port" pasted into the host box
              if (m) { host = m[1]; if (!port) port = m[2]; }
              if (!g("user") || !g("pass") || !host || !port) { note = t("pxMissing"); draw(); return; }
              if (!/^\d{1,5}$/.test(port) || +port < 1 || +port > 65535) { note = t("pxBadPort"); draw(); return; }
              v = `http://${encodeURIComponent(g("user"))}:${encodeURIComponent(g("pass"))}@${host}:${port}`;
            } else v = el.querySelector(`[data-keyin="${id}"]`).value;
            if (v.trim()) put("PUT", "/api/web/keys", { engine: id, key: v }, t("saved"));
          };
        });
        el.querySelectorAll("[data-keyrm]").forEach((b) => { b.onclick = () => put("DELETE", "/api/web/keys", { engine: b.dataset.keyrm }); });
      };
      await draw();
    },
  });
})();
