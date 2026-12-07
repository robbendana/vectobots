// VectoCode starter templates and "Set up with Bots" host cards. One file, so it can be left out (remove its script tag).
// - MB.codeTemplates.paintNew(el, S, repaint): the "Or start from a template" list on the New project screen.
// - MB.codeTemplates.start(id, name): makes the project (POST /api/vc/templates/{id}/start). Only the person can; a Bot gets 403.
// - MB.codeParts.hostPlans(el, project, opts): (not drawn on any screen now: Netlify is not offered and Railway is "Not yet") the Deploy sheet cards for Netlify and Railway (Vercel has the real Deploy above). They only PREPARE a setup file
//   as a Change card in To decide. Nothing is sent to any host, nothing is spent. Going live on those hosts is not built.
// Words go through t() with Spanish (Mexico, "tú"), because this app has no wider translation layer yet.
(() => {
  "use strict";
  const ES = {
    "Or start from a template": "O empieza con una plantilla",
    "Client CRM": "CRM de clientes", "Keep contacts, companies, deal stages, notes and the next follow-up date in one place.": "Guarda contactos, empresas, etapas de trato, notas y la fecha del próximo seguimiento en un solo lugar.",
    "Client tracker": "Seguimiento de clientes", "See who you work with, where it stands, when you last spoke and who is waiting on whom.": "Mira con quién trabajas, en qué va todo, cuándo hablaron por última vez y quién espera a quién.",
    "Income and expenses": "Ingresos y gastos", "A record keeper for what comes in, what goes out and your profit each month. Not tax advice.": "Un registro de lo que entra, lo que sale y tu ganancia de cada mes. No es asesoría fiscal.",
    "KPI dashboard": "Panel de indicadores", "A few numbers you type or import, with simple charts and a week or month compare.": "Unos pocos números que escribes o importas, con gráficas sencillas y una comparación por semana o mes.",
    "Set up with Bots": "Configurar con Bots", "What gets added": "Qué se agrega",
    "VectoCode adds one setup file, {0}, to your working copy. It is written from a fixed template for plain pages with no build step.": "VectoCode agrega un archivo de configuración, {0}, a tu copia de trabajo. Se escribe desde una plantilla fija para páginas simples, sin paso de compilación.",
    "This file has not been tried on {0} yet.": "Este archivo todavía no se ha probado en {0}.",
    "Tap Prepare for {0}. VectoCode saves the file in your working copy and adds a card in To decide.": "Toca Preparar para {0}. VectoCode guarda el archivo en tu copia de trabajo y agrega una tarjeta en Por decidir.",
    "The file is saved so you can see it in Changes. Approve keeps it. Reject takes it back out.": "El archivo queda guardado para que lo veas en Cambios. Aprobar lo conserva. Rechazar lo quita.",
    "A project started from a template stays on this server for now. Putting it online is not built yet.": "Un proyecto que empezó con una plantilla se queda en este servidor por ahora. Publicarlo en internet todavía no está listo.",
    "{0} will publish {1}.": "{0} publicará {1}.", "the top folder": "la carpeta principal", "the {0} folder": "la carpeta {0}",
    "You asked for changes to this file. Decide on it in To decide.": "Pediste cambios a este archivo. Decide sobre él en Por decidir.",
    "The file is saved and kept. Nothing more to do here.": "El archivo está guardado y conservado. No hay nada más que hacer aquí.",
    "This project already has {0}. Nothing was added.": "Este proyecto ya tiene {0}. No se agregó nada.",
    "There is no index.html in the top folder, dist, docs or public, so there is no plain page to publish. Nothing was added.": "No hay un index.html en la carpeta principal, dist, docs ni public, así que no hay una página simple que publicar. No se agregó nada.",
    "Railway would not know which folder to serve, because the page is not in the top folder. Nothing was added.": "Railway no sabría qué carpeta servir, porque la página no está en la carpeta principal. No se agregó nada.",
    "The host sets its prices. Some hosts have free plans. When going live is built, you will approve any amount in dollars before it is spent.": "El servicio fija sus precios. Algunos tienen planes gratis. Cuando se pueda publicar, aprobarás cualquier monto en dólares antes de gastarlo.",
    "This project has a build setup, so a setup file made for plain pages could stop it from building. Nothing was added.": "Este proyecto tiene una configuración de compilación, así que un archivo hecho para páginas simples podría impedir que compile. No se agregó nada.", "Prepare a setup file for Netlify or Railway. Deploy above sends your work to GitHub and Vercel. Going live on Netlify and Railway is not built.": "Prepara un archivo de configuración para Netlify o Railway. Publicar, arriba, envía tu trabajo a GitHub y Vercel. Publicar en Netlify y Railway todavía no está listo.",
    "Steps": "Pasos", "What it can cost": "Cuánto puede costar", "Now": "Ahora", "Later": "Después",
    "Going live on this host is not built.": "Publicar en este servicio todavía no está listo.",
    "Prepare for {0}": "Preparar para {0}", "Prepared": "Preparado", "Done. The setup file for {0} is waiting in To decide.": "Listo. El archivo de configuración de {0} espera en Por decidir.",
    "Could not load this": "No se pudo cargar", "Try again": "Intentar de nuevo", "Loading…": "Cargando…", "That didn't work. Try again.": "No funcionó. Intenta de nuevo.",
    "This project has no working copy yet, so there is nothing to add the file to.": "Este proyecto aún no tiene copia de trabajo, así que no hay dónde agregar el archivo.",
    "The file is already prepared. Decide on it in To decide.": "El archivo ya está preparado. Decide en Por decidir.",
  };
  const lang = () => { try { const m = typeof MB.lang === "function" ? MB.lang() : MB.lang; if (m === "es" || m === "en") return m; } catch { /* use the next */ } try { const p = new URLSearchParams(location.search).get("lang"); if (p === "es" || p === "en") return p; } catch { /* no query */ } return /^es/i.test(document.documentElement.lang || navigator.language || "") ? "es" : "en"; };
  const t = (en, ...a) => { let s = lang() === "es" && ES[en] ? ES[en] : en; a.forEach((x, i) => { s = s.replace(`{${i}}`, () => x); }); return s; };
  const esc = (x) => MB.esc(x);
  const TPLS = [["crm", "Client CRM", "Keep contacts, companies, deal stages, notes and the next follow-up date in one place."],
    ["tracker", "Client tracker", "See who you work with, where it stands, when you last spoke and who is waiting on whom."],
    ["books", "Income and expenses", "A record keeper for what comes in, what goes out and your profit each month. Not tax advice."],
    ["kpi", "KPI dashboard", "A few numbers you type or import, with simple charts and a week or month compare."]];

  function paintNew(el, S, repaint) {
    if (!el) return;
    el.innerHTML = `<div class="vx-label" id="vx-tpllabel">${esc(t("Or start from a template"))}</div>
      <div class="vx-card vx-rows" role="radiogroup" aria-labelledby="vx-tpllabel">${TPLS.map(([id, n, d]) => `<button type="button" class="vx-row vx-opt" role="radio" aria-checked="${S.newTpl === id}" data-tpl="${id}"><span class="vx-radio" aria-hidden="true"></span><span class="vx-rmain"><b class="vx-rt">${esc(t(n))}</b><span class="mb-sub vx-rs">${esc(t(d))}</span></span></button>`).join("")}</div>`;
    el.onclick = (e) => { const b = e.target.closest("[data-tpl]"); if (!b) return; S.newTpl = S.newTpl === b.dataset.tpl ? "" : b.dataset.tpl; if (S.newTpl) S.newRepo = ""; repaint(); };
  }
  const start = (id, name) => MB.api("POST", `/api/vc/templates/${encodeURIComponent(id)}/start`, name ? { name, lang: lang() } : { lang: lang() });
  const nameOf = (id) => { const x = TPLS.find((r) => r[0] === id); return x ? t(x[1]) : ""; };

  // ---- the Deploy sheet cards ----
  function hostPlans(el, project, opts) {
    const root = document.createElement("div");
    root.className = "cp ct";
    el.replaceChildren(root);
    const st = { data: null, online: "", err: "", busy: "", done: "" };
    const base = `/api/vc/projects/${encodeURIComponent(project.id)}`;
    const fail = (e) => (e && e.message && !/^HTTP \d+/.test(e.message) ? e.message : t("That didn't work. Try again."));
    const fileNote = (h) => !h.state ? "" : `<div class="cp-sub" role="status">${esc(h.state === "pending" ? t("The file is already prepared. Decide on it in To decide.") : h.state === "kept" ? t("The file is saved and kept. Nothing more to do here.") : h.state === "changes" ? t("You asked for changes to this file. Decide on it in To decide.") : t("This project already has {0}. Nothing was added.", h.file))}</div>`;
    const card = (h) => {
      const dis = !h.can_prepare || !!st.busy;
      return `<div class="d-card cp-card ct-card" data-host="${esc(h.id)}"><div class="cp-pad"><div class="ct-top"><h3 class="ct-name">${esc(h.name)}</h3><span class="mb-chip">${esc(t("Going live on this host is not built."))}</span></div>
        <div class="cp-sublab nopad">${esc(t("What gets added"))}</div><div class="cp-t cp-plain">${esc(t("VectoCode adds one setup file, {0}, to your working copy. It is written from a fixed template for plain pages with no build step.", h.file))} ${esc(t("This file has not been tried on {0} yet.", h.name))}</div>
        <div class="cp-sublab nopad">${esc(t("Steps"))}</div>
        <ol class="cp-steps">${[["Tap Prepare for {0}. VectoCode saves the file in your working copy and adds a card in To decide.", h.name], ["The file is saved so you can see it in Changes. Approve keeps it. Reject takes it back out."]].map(([x, y]) => `<li>${esc(t(x, y))}</li>`).join("")}</ol>
        <div class="cp-sublab nopad">${esc(t("What it can cost"))}</div><div class="cp-t cp-plain">${esc(t("The host sets its prices. Some hosts have free plans. When going live is built, you will approve any amount in dollars before it is spent."))}</div>
        ${h.why ? `<div class="cp-sub" role="status">${esc(lang() === "es" && h.why_es ? h.why_es : t(h.why))}</div>` : ""}${!h.why && h.folder && h.state !== "own" ? `<div class="cp-t cp-plain">${esc(t("{0} will publish {1}.", h.name, h.folder === "." ? t("the top folder") : t("the {0} folder", h.folder)))}</div>` : ""}${fileNote(h)}</div>
        <div class="cp-btns cp-pad"><button type="button" class="mb-btn" data-host-go="${esc(h.id)}" ${dis ? "disabled" : ""}>${esc(h.prepared && h.state !== "own" ? t("Prepared") : t("Prepare for {0}", h.name))}</button></div></div>`;
    };
    const draw = () => {
      if (!root.isConnected) return;
      root.innerHTML = `<h2 class="cp-h">${esc(t("Set up with Bots"))}</h2><div class="cp-sub">${esc(t("Prepare a setup file for Netlify or Railway. Deploy above sends your work to GitHub and Vercel. Going live on Netlify and Railway is not built."))}</div>${st.online ? `<div class="cp-sub ct-online" role="status">${esc(t(st.online))}</div>` : ""}
        ${st.err ? `<div class="cp-msg" role="alert">${esc(st.err)}</div>` : ""}${st.done ? `<div class="cp-status" role="status">${esc(st.done)}</div>` : ""}
        ${st.data ? st.data.map(card).join("") : `<div class="cp-empty" role="status"><b>${esc(t("Loading…"))}</b></div>`}`;
    };
    const load = async () => { try { const d = await MB.api("GET", `${base}/host-plans`); st.data = d.hosts || []; st.online = d.online || ""; st.err = ""; } catch (e) { st.err = fail(e); st.data = st.data || []; } draw(); };
    root.addEventListener("click", async (e) => {
      const b = e.target.closest("[data-host-go]");
      if (!b || b.disabled || st.busy) return;
      const id = b.dataset.hostGo; st.busy = id; st.err = ""; st.done = ""; draw();
      try { await MB.api("POST", `${base}/host-plans/${encodeURIComponent(id)}/prepare`, { lang: lang() }); const h = (st.data || []).find((x) => x.id === id); st.done = t("Done. The setup file for {0} is waiting in To decide.", h ? h.name : id); if (opts && opts.refresh) opts.refresh(); }
      catch (err) { st.err = fail(err); }
      st.busy = ""; await load();
    });
    draw(); load();
  }

  MB.codeTemplates = { t, paintNew, start, nameOf };
  MB.codeParts = MB.codeParts || {};
  MB.codeParts.hostPlans = (el, p, o) => void hostPlans(el, p, o);
})();
