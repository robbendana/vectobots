// Seat page: invite acceptance, sign-in, shared Bots, one conversation per Bot. Its own tiny t() (English, Spanish).
// Talks only to /seat/api/*. Everything a person or Bot wrote is put on the page as text, never as HTML.
(() => {
  "use strict";
  const S = {
    en: {
      app: "VectoBots", loading: "Loading…", signIn: "Sign in", signOut: "Sign out", login: "Login name", password: "Password", newPassword: "Choose a password",
      again: "Type it again", join: "Set password and sign in", joinH: "You are invited", joinP: "You were invited to the team. Choose a password to start.", joinMin: "At least 10 characters.",
      noticeH: "Before you start", notice: "{owner} can read all your chats with these Bots, to help you, to supervise the work and to protect the business. Your messages go to an AI provider outside Mexico (such as Anthropic, OpenAI or DeepSeek). Answers come from AI and can be wrong. Please do not send health or other sensitive information unless you need to. To ask to see, correct or delete your chats, or to leave, ask {owner}.", noticeTick: "I have read this and agree.", noticeNeed: "Tick the box to continue.", noticeGo: "Continue",
      mismatch: "The two passwords do not match.", short: "The password needs at least 10 characters.", badLogin: "That did not work. Check the name and password.",
      badLink: "This link has expired or was already used. Ask {owner} for a new one.", ownerWord: "the owner", locked: "Too many tries. Wait a little and try again.",
      signInH: "Sign in", signInP: "Use the login name and password you were given.", bots: "Bots shared with you", noBots: "No Bots are shared with you yet. Ask {owner}.",
      waitingH: "Needs {owner}", you: "You", back: "Back", send: "Send", message: "Message", stop: "Stop", empty: "Say hello to start.", busy: "The Bot is busy. Your message will go when it is free.",
      sent: "Sending…", waitFor: "Needs {owner}", approved: "Approved", denied: "Not approved", seatRole: { guest: "Guest", assistant: "Assistant" },
      banner: "{owner} can read your conversations with these Bots. You cannot see anyone else's.", text: "Text", normal: "Normal", larger: "Larger", lang: "Language",
      unavailable: "This Bot is not available right now.", cap: "You have reached today's limit. Try again tomorrow.", offline: "No connection. Try again.", generic: "Something went wrong. Try again.",
      off: "This page is not available.", signedAs: "Signed in as {name}", role: "Role",
      tabBots: "Bots", tabToday: "Today", tabTeam: "Team", tabMade: "Made", tabs: "Sections", own: "Yours", sharedBot: "Shared", spend: "You have used {amt} of {cap} today. The limit is checked when a reply starts, so one long reply can end over.", capLine: "Daily limit",
      todayWaiting: "Needs {owner}", todayReplies: "New replies", todayMade: "New things made", nothingNew: "Nothing new since your last visit.", markSeen: "Mark as seen", seenDone: "Marked as seen.",
      teamH: "Your Bots", mates: "Your teammates", matesNone: "No teammates yet.", stFree: "Free", stBusy: "Working", stWaiting: "Needs {owner}", forMe: "for you", forWho: "for {name}", since: "since {when}",
      working: "{n} working", waitingN: "Needs {owner}: {n}", teamNote: "You see what each Bot is doing, never what anyone wrote.",
      madeH: "What your Bots made", madeNone: "Nothing yet. When one of your Bots makes a page or file, it shows here.", open: "Open", closeView: "Close", viewOnly: "You can look, not change. Only {owner} can make anything go live.",
      notViewable: "This file cannot be shown here. Ask {owner}.", version: "Version {n}", viewOf: "Made by {bot}",
      k: { pay: "a payment", send_message: "send a message", post_public: "post in public", laptop_control: "use the computer", deploy_prod: "go live", push_main: "change the main code", delete: "delete something", deploy_preview: "show a preview", push_branch: "save code changes", connector_write: "change an app", browser_submit: "send a form", routine_change: "change a routine", shell_risky: "run a command", other: "an approval" },
      // Server answers, by code: the server sends a key, this page picks the words.
      e: {
        accept_needed: "Tick the box to continue.", no_key: "Your Bots need an AI key that only the owner can add. Ask {owner}.", bad_login: "That did not work. Check the name and password.", bad_link: "This link has expired or was already used. Ask {owner} for a new one.", unavailable: "This Bot is not available right now.",
        cap: "You have reached today's limit. Try again tomorrow.", busy: "Your Bots are working and today's limit is held for them. Try again when one finishes.", locked: "Too many tries. Wait a little and try again.", write_first: "Write a message first.", too_long: "That message is too long.",
        short_password: "The password needs at least 10 characters.", wrong_current: "The current password is not right.", rate: "You are sending too fast. Wait a moment.",
        not_allowed: "Not allowed.", not_found: "This Bot is not available right now.", save_failed: "Could not save that. Try again.", insecure: "This page needs a secure (HTTPS) address.", signin: "Sign in again.",
      },
      // Lines the server writes in the thread, by key.
      n: { no_key: "Your Bots need an AI key that only the owner can add. Ask the owner.", unavailable: "This Bot is not available right now.", cap: "You have reached today's limit. Try again tomorrow.", busy: "Your Bots are working and today's limit is held for them. Try again when one finishes.", restart: "A server restart interrupted this. Send it again if you still need it.", stopped: "Stopped.", paused: "This Bot is paused for now. Try again later." },
    },
    es: {
      app: "VectoBots", loading: "Cargando…", signIn: "Entrar", signOut: "Salir", login: "Nombre de usuario", password: "Contraseña", newPassword: "Elige una contraseña",
      again: "Escríbela otra vez", join: "Guardar contraseña y entrar", joinH: "Te invitaron", joinP: "Te invitaron al equipo. Elige una contraseña para empezar.", joinMin: "Al menos 10 caracteres.",
      noticeH: "Antes de empezar", notice: "{owner} puede leer todas tus conversaciones con estos Bots, para ayudarte, supervisar el trabajo y proteger el negocio. Tus mensajes van a un proveedor de IA fuera de México (como Anthropic, OpenAI o DeepSeek). Las respuestas vienen de una IA y pueden estar equivocadas. Por favor no envíes información de salud ni otra información sensible si no hace falta. Para pedir ver, corregir o borrar tus conversaciones, o para salir, habla con {owner}.", noticeTick: "Lo leí y estoy de acuerdo.", noticeNeed: "Marca la casilla para continuar.", noticeGo: "Continuar",
      mismatch: "Las dos contraseñas no coinciden.", short: "La contraseña necesita al menos 10 caracteres.", badLogin: "No funcionó. Revisa el nombre y la contraseña.",
      badLink: "Este enlace venció o ya se usó. Pide uno nuevo a {owner}.", ownerWord: "la persona dueña", locked: "Demasiados intentos. Espera un poco y vuelve a probar.",
      signInH: "Entrar", signInP: "Usa el nombre de usuario y la contraseña que te dieron.", bots: "Bots compartidos contigo", noBots: "Todavía no te comparten ningún Bot. Pregunta a {owner}.",
      waitingH: "Necesita a {owner}", you: "Tú", back: "Atrás", send: "Enviar", message: "Mensaje", stop: "Detener", empty: "Saluda para empezar.", busy: "El Bot está ocupado. Tu mensaje saldrá cuando esté libre.",
      sent: "Enviando…", waitFor: "Necesita a {owner}", approved: "Aprobado", denied: "No aprobado", seatRole: { guest: "Invitado", assistant: "Asistente" },
      banner: "{owner} puede leer tus conversaciones con estos Bots. Tú no ves las de nadie más.", text: "Texto", normal: "Normal", larger: "Más grande", lang: "Idioma",
      unavailable: "Este Bot no está disponible ahora.", cap: "Llegaste al límite de hoy. Vuelve a intentar mañana.", offline: "Sin conexión. Vuelve a intentar.", generic: "Algo salió mal. Vuelve a intentar.",
      off: "Esta página no está disponible.", signedAs: "Sesión de {name}", role: "Rol",
      tabBots: "Bots", tabToday: "Hoy", tabTeam: "Equipo", tabMade: "Hecho", tabs: "Secciones", own: "Tuyo", sharedBot: "Compartido", spend: "Has usado {amt} de {cap} hoy. El límite se revisa cuando empieza una respuesta, así que una respuesta larga puede terminar por encima.", capLine: "Límite diario",
      todayWaiting: "Necesita a {owner}", todayReplies: "Respuestas nuevas", todayMade: "Cosas nuevas hechas", nothingNew: "Nada nuevo desde tu última visita.", markSeen: "Marcar como visto", seenDone: "Marcado como visto.",
      teamH: "Tus Bots", mates: "Tu equipo", matesNone: "Todavía no hay compañeros.", stFree: "Libre", stBusy: "Trabajando", stWaiting: "Necesita a {owner}", forMe: "para ti", forWho: "para {name}", since: "desde {when}",
      working: "{n} trabajando", waitingN: "Necesita a {owner}: {n}", teamNote: "Ves lo que hace cada Bot, nunca lo que escribió nadie.",
      madeH: "Lo que hicieron tus Bots", madeNone: "Todavía nada. Cuando uno de tus Bots haga una página o un archivo, aparece aquí.", open: "Abrir", closeView: "Cerrar", viewOnly: "Puedes mirar, no cambiar. Solo {owner} puede publicar algo en vivo.",
      notViewable: "Este archivo no se puede mostrar aquí. Pídelo a {owner}.", version: "Versión {n}", viewOf: "Hecho por {bot}",
      k: { pay: "un pago", send_message: "enviar un mensaje", post_public: "publicar en público", laptop_control: "usar la computadora", deploy_prod: "publicar en vivo", push_main: "cambiar el código principal", delete: "borrar algo", deploy_preview: "mostrar una vista previa", push_branch: "guardar cambios de código", connector_write: "cambiar una app", browser_submit: "enviar un formulario", routine_change: "cambiar una rutina", shell_risky: "ejecutar un comando", other: "una aprobación" },
      e: {
        accept_needed: "Marca la casilla para continuar.", no_key: "Tus Bots necesitan una llave de IA que solo puede agregar {owner}. Pídesela.", bad_login: "No funcionó. Revisa el nombre y la contraseña.", bad_link: "Este enlace venció o ya se usó. Pide uno nuevo a {owner}.", unavailable: "Este Bot no está disponible ahora.",
        cap: "Llegaste al límite de hoy. Vuelve a intentar mañana.", busy: "Tus Bots están trabajando y el límite de hoy está reservado para ellos. Vuelve a intentar cuando uno termine.", locked: "Demasiados intentos. Espera un poco y vuelve a probar.", write_first: "Escribe un mensaje primero.", too_long: "Ese mensaje es demasiado largo.",
        short_password: "La contraseña necesita al menos 10 caracteres.", wrong_current: "La contraseña actual no es correcta.", rate: "Estás enviando muy rápido. Espera un momento.",
        not_allowed: "No permitido.", not_found: "Este Bot no está disponible ahora.", save_failed: "No se pudo guardar. Vuelve a intentar.", insecure: "Esta página necesita una dirección segura (HTTPS).", signin: "Vuelve a entrar.",
      },
      n: { no_key: "Tus Bots necesitan una llave de IA que solo puede agregar la persona dueña. Pídesela.", unavailable: "Este Bot no está disponible ahora.", cap: "Llegaste al límite de hoy. Vuelve a intentar mañana.", busy: "Tus Bots están trabajando y el límite de hoy está reservado para ellos. Vuelve a intentar cuando uno termine.", restart: "Un reinicio del servidor lo interrumpió. Envíalo otra vez si aún lo necesitas.", stopped: "Detenido.", paused: "Este Bot está en pausa por ahora. Vuelve a intentar más tarde." },
    },
  };
  const store = { get(k) { try { return localStorage.getItem(k); } catch { return null; } }, set(k, v) { try { localStorage.setItem(k, v); } catch { /* private window */ } } };
  let lang = store.get("seat.lang") || ((navigator.language || "en").toLowerCase().startsWith("es") ? "es" : "en");
  if (!S[lang]) lang = "en";
  const t = (k, v) => {
    let s = S[lang][k] ?? S.en[k] ?? k;
    if (typeof s !== "string") return s;
    for (const n in v || {}) s = s.split(`{${n}}`).join(v[n]);
    return s;
  };
  const setText = (v) => { if (v === "larger") document.documentElement.dataset.text = "larger"; else delete document.documentElement.dataset.text; store.set("seat.text", v); };
  setText(store.get("seat.text") === "larger" ? "larger" : "normal");

  const esc = (x) => String(x ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  const $app = document.getElementById("app");
  const st = { me: null, bots: [], waiting: [], bot: null, msgs: [], view: "boot", err: "", busy: false, joinToken: "", ev: null, poll: 0, tab: "bots", today: null, team: null, made: null, viewing: null };

  async function api(method, path, body) {
    let res;
    try { res = await fetch("/seat/api" + path, { method, credentials: "same-origin", headers: body ? { "content-type": "application/json" } : {}, body: body ? JSON.stringify(body) : undefined }); }
    catch { throw Object.assign(new Error(t("offline")), { status: 0 }); }
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw Object.assign(new Error(data.error || ""), { status: res.status, data });
    return data;
  }
  // The words for a server answer: by its code. (An answer without a code gets the plain "something went wrong".)
  const code = (c, v) => { const m = (S[lang].e || {})[c] ?? S.en.e[c]; return m == null ? "" : t0(m, v); };
  const t0 = (s, v) => { for (const n in v || {}) s = s.split(`{${n}}`).join(v[n]); return s; };
  const words = (e) => (e.status === 0 ? e.message : code(e.data?.code, { owner: owner() }) || (e.status === 409 || e.status === 404 ? t("unavailable") : e.status === 429 ? t("locked") : t("generic")));
  const owner = () => (st.me && st.me.owner_name) || t("ownerWord");

  const IC_CHEV = `<svg class="sp-chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>`;
  const seg = (name, cur, opts) => `<span class="sp-seg" role="group" aria-label="${esc(name)}">${opts.map(([v, l]) => `<button type="button" data-${name === t("lang") ? "lang" : "text"}="${v}" aria-pressed="${cur === v}" class="${cur === v ? "on" : ""}">${esc(l)}</button>`).join("")}</span>`;
  const foot = () => `<div class="sp-foot"><span class="sp-opts"><span>${esc(t("text"))}</span>${seg(t("text"), document.documentElement.dataset.text === "larger" ? "larger" : "normal", [["normal", t("normal")], ["larger", t("larger")]])}</span>
    <span class="sp-opts"><span>${esc(t("lang"))}</span>${seg(t("lang"), lang, [["en", "EN"], ["es", "ES"]])}</span></div>`;
  const brand = () => `<span class="sp-brand"><span class="sp-quilt" aria-hidden="true"><i></i><i></i><i></i><i></i></span>${esc(t("app"))}</span>`;
  const face = (b) => `<span class="sp-face" data-l="${esc((b.name || "?").trim().charAt(0).toUpperCase())}" aria-hidden="true">${b.face && /^(\/|https:)/.test(b.face) ? `<img src="${esc(b.face)}" alt="" />` : esc((b.name || "?").trim().charAt(0).toUpperCase())}</span>`;
  const err = () => (st.note && !st.err ? `<p class="sp-note">${esc(st.note)}</p>` : "") + (st.err ? `<p class="sp-err" role="alert">${esc(st.err)}</p>` : "");
  const shell = (cls, inner) => { $app.innerHTML = `<div class="sp ${cls}"><div class="sp-card">${inner}${foot()}</div></div>`; };

  function draw() {
    stopLive();
    if (st.view === "boot") return shell("narrow", `<div class="sp-body"><p class="sp-p">${esc(t("loading"))}</p></div>`);
    if (st.view === "off") return shell("narrow", `<div class="sp-head">${brand()}</div><div class="sp-body"><p class="sp-p">${esc(t("off"))}</p></div>`);
    if (st.view === "join") return shell("narrow", `<div class="sp-head">${brand()}</div>
      <form class="sp-body" id="f-join"><h1 class="sp-h">${esc(t("joinH"))}</h1><p class="sp-p">${esc(t("joinP"))}</p>
        <input class="sp-hide" type="text" autocomplete="username" tabindex="-1" aria-hidden="true" />
        <div><div class="sp-field"><label class="sp-lab" for="pw1">${esc(t("newPassword"))}</label><input class="sp-in" id="pw1" type="password" autocomplete="new-password" minlength="10" required /></div>
        <div class="sp-field"><label class="sp-lab" for="pw2">${esc(t("again"))}</label><input class="sp-in" id="pw2" type="password" autocomplete="new-password" minlength="10" required /></div></div>
        <p class="sp-note">${esc(t("joinMin"))}</p>
        <div class="sp-field"><h2 class="sp-h sp-h2">${esc(t("noticeH"))}</h2><p class="sp-p">${esc(t("notice", { owner: owner() }))}</p>
        <label class="sp-lab" for="accept" style="display:flex;gap:.6rem;align-items:center;min-height:44px"><input id="accept" type="checkbox" style="width:22px;height:22px" /> <span>${esc(t("noticeTick"))}</span></label></div>${err()}
        <button class="sp-btn primary wide" type="submit" ${st.busy ? "disabled" : ""}>${esc(t("join"))}</button></form>`);
    if (st.view === "login") return shell("narrow", `<div class="sp-head">${brand()}</div>
      <form class="sp-body" id="f-login"><h1 class="sp-h">${esc(t("signInH"))}</h1><p class="sp-p">${esc(t("signInP"))}</p>
        <div><div class="sp-field"><label class="sp-lab" for="lg">${esc(t("login"))}</label><input class="sp-in" id="lg" autocomplete="username" autocapitalize="none" spellcheck="false" required /></div>
        <div class="sp-field"><label class="sp-lab" for="pw">${esc(t("password"))}</label><input class="sp-in" id="pw" type="password" autocomplete="current-password" required /></div></div>
        ${err()}<button class="sp-btn primary wide" type="submit" ${st.busy ? "disabled" : ""}>${esc(t("signIn"))}</button></form>`);
    if (st.view === "notice") return shell("narrow", `<div class="sp-head">${brand()}</div>
      <form class="sp-body" id="f-notice"><div class="sp-field"><h2 class="sp-h sp-h2">${esc(t("noticeH"))}</h2><p class="sp-p">${esc(t("notice", { owner: owner() }))}</p>
        <label class="sp-lab" for="accept" style="display:flex;gap:.6rem;align-items:center;min-height:44px"><input id="accept" type="checkbox" style="width:22px;height:22px" /> <span>${esc(t("noticeTick"))}</span></label></div>${err()}
        <button class="sp-btn primary wide" type="submit" ${st.busy ? "disabled" : ""}>${esc(t("noticeGo"))}</button></form>`);
    if (st.view === "chat") return drawChat();
    if (st.view === "viewer") return drawViewer();
    return drawList();
  }

  const money = (n) => `$${Number(n || 0).toFixed(2)}`;
  const kindWords = (k) => (S[lang].k || {})[k] ?? S.en.k[k] ?? S.en.k.other;
  const clock = (ms) => { try { return new Date(ms).toLocaleTimeString(lang, { hour: "numeric", minute: "2-digit" }); } catch { return ""; } };
  const TABS = [["bots", "tabBots"], ["today", "tabToday"], ["team", "tabTeam"], ["made", "tabMade"]];
  const todayCount = () => (st.today ? (st.today.waiting || []).length + (st.today.replies || []).length + (st.today.made || []).length : 0);
  const tabsHtml = () => `<div class="sp-tabs" role="group" aria-label="${esc(t("tabs"))}">${TABS.map(([id, k]) => `<button type="button" data-tab="${id}" aria-pressed="${st.tab === id}" class="${st.tab === id ? "on" : ""}">${esc(t(k))}${id === "today" && todayCount() ? ` <span class="sp-n">${todayCount()}</span>` : ""}</button>`).join("")}</div>`;
  const stateChip = (r) => `<span class="sp-chip sp-st-${esc(r.state)}">${esc(r.state === "waiting" ? t("stWaiting", { owner: r.waiting_on || owner() }) : t(r.state === "busy" ? "stBusy" : "stFree"))}</span>`;

  function botsPanel() {
    const rows = st.bots.map((b) => `<button type="button" class="sp-row" data-bot="${esc(b.id)}">${face(b)}<b>${esc(b.name)}</b><span class="sp-chip">${esc(t(b.own ? "own" : "sharedBot"))}</span><span class="sp-grow"></span>${IC_CHEV}</button>`).join("");
    const list = st.bots.length ? `<div class="sp-list">${rows}</div>` : `<p class="sp-p">${esc(t("noBots", { owner: owner() }))}</p>`;
    const wait = st.waiting.length ? `<div><h2 class="sp-h sp-h2">${esc(t("waitingH", { owner: owner() }))}</h2><ul class="sp-wait">${st.waiting.map((w) => `<li>${esc(w.title)}${w.bot_name ? ` <span class="sp-sub">· ${esc(w.bot_name)}</span>` : ""}</li>`).join("")}</ul></div>` : "";
    return `<h1 class="sp-h">${esc(t("bots"))}</h1>${list}${wait}`;
  }
  function todayPanel() {
    const d = st.today;
    if (!d) return `<p class="sp-p">${esc(t("loading"))}</p>`;
    const sec = (title, items) => (items.length ? `<div><h2 class="sp-h sp-h2">${esc(title)}</h2><ul class="sp-wait">${items.join("")}</ul></div>` : "");
    const w = (d.waiting || []).map((x) => `<li>${esc(x.title)} <span class="sp-sub">· ${esc(x.bot_name)} · ${esc(kindWords(x.kind))}</span></li>`);
    const r = (d.replies || []).map((x) => `<li><button type="button" class="sp-link" data-bot="${esc(x.bot_id)}">${esc(x.bot_name)}</button> <span class="sp-sub">${esc(clock(x.at))}</span><div class="sp-sub sp-clip">${esc(x.preview)}</div></li>`);
    const m = (d.made || []).map((x) => `<li><button type="button" class="sp-link" data-made="${esc(x.id)}">${esc(x.title)}</button> <span class="sp-sub">· ${esc(x.bot_name)}</span></li>`);
    const any = w.length + r.length + m.length;
    return `${sec(t("todayWaiting", { owner: owner() }), w)}${sec(t("todayReplies"), r)}${sec(t("todayMade"), m)}${any ? "" : `<p class="sp-p">${esc(t("nothingNew"))}</p>`}
      ${r.length || m.length ? `<div><button type="button" class="sp-btn" id="seen">${esc(t("markSeen"))}</button></div>` : ""}`;
  }
  function teamPanel() {
    const d = st.team;
    if (!d) return `<p class="sp-p">${esc(t("loading"))}</p>`;
    const rows = (d.bots || []).map((r) => `<div class="sp-trow">${face(r.bot)}<div class="sp-grow"><div><b>${esc(r.bot.name)}</b> <span class="sp-chip">${esc(t(r.bot.own ? "own" : "sharedBot"))}</span> ${stateChip(r)}</div>
        ${r.state !== "free" ? `<div class="sp-sub">${esc(r.for_me ? t("forMe") : t("forWho", { name: r.for }))}${r.since ? ` · ${esc(t("since", { when: clock(r.since) }))}` : ""}${r.state === "waiting" ? ` · ${esc(r.label || kindWords(r.kind))}` : ""}</div>` : ""}</div></div>`).join("");
    const mates = (d.mates || []).map((m) => `<li><b>${esc(m.name)}</b>${m.job_note ? ` <span class="sp-sub">· ${esc(m.job_note)}</span>` : ""}<div class="sp-sub">${esc(t("working", { n: m.working }))} · ${esc(t("waitingN", { n: m.waiting, owner: owner() }))}</div></li>`).join("");
    return `<h1 class="sp-h">${esc(t("teamH"))}</h1><div class="sp-list sp-trows">${rows || `<p class="sp-p" style="padding:.75rem">${esc(t("noBots", { owner: owner() }))}</p>`}</div>
      <div><h2 class="sp-h sp-h2">${esc(t("mates"))}</h2>${mates ? `<ul class="sp-wait sp-mates">${mates}</ul>` : `<p class="sp-p">${esc(t("matesNone"))}</p>`}</div><p class="sp-note">${esc(t("teamNote"))}</p>`;
  }
  function madePanel() {
    const d = st.made;
    if (!d) return `<p class="sp-p">${esc(t("loading"))}</p>`;
    const rows = d.map((x) => `<div class="sp-trow"><div class="sp-grow"><div><b>${esc(x.title)}</b></div><div class="sp-sub">${esc(t("viewOf", { bot: x.bot_name }))} · ${esc(t("version", { n: x.version }))} · ${esc(clock(x.at))}</div>
        ${x.viewable ? "" : `<div class="sp-sub">${esc(t("notViewable", { owner: owner() }))}</div>`}</div>${x.viewable ? `<button type="button" class="sp-btn" data-made="${esc(x.id)}">${esc(t("open"))}</button>` : ""}</div>`).join("");
    return `<h1 class="sp-h">${esc(t("madeH"))}</h1>${d.length ? `<div class="sp-list sp-trows">${rows}</div>` : `<p class="sp-p">${esc(t("madeNone"))}</p>`}<p class="sp-note">${esc(t("viewOnly", { owner: owner() }))}</p>`;
  }
  function drawList() {
    const me = st.me || {};
    const panel = st.tab === "today" ? todayPanel() : st.tab === "team" ? teamPanel() : st.tab === "made" ? madePanel() : botsPanel();
    shell("", `<div class="sp-head">${brand()}<span class="sp-grow"></span><span class="sp-sub" style="text-align:right">${esc(me.name || "")}${me.job_note ? ` · ${esc(me.job_note)}` : ""}</span>
      <button type="button" class="sp-btn quiet" id="out">${esc(t("signOut"))}</button></div>
      <div class="sp-body"><p class="sp-banner">${esc(t("banner", { owner: owner() }))}</p>
        <p class="sp-spend" id="spend">${esc(t("spend", { amt: money(me.spent_today_usd), cap: money(me.daily_cap_usd) }))}</p>${tabsHtml()}<div class="sp-panel">${panel}</div></div>`);
    startListLive();
  }
  function drawViewer() {
    const v = st.viewing || {};
    shell("chat", `<div class="sp-head"><button type="button" class="sp-btn quiet" id="vback">${esc(t("back"))}</button><span class="sp-grow sp-title">${esc(v.title || "")}</span><button type="button" class="sp-btn quiet" id="vclose">${esc(t("closeView"))}</button></div>
      <p class="sp-note" style="margin:.5rem 1rem 0">${esc(t("viewOnly", { owner: owner() }))}</p>
      <div class="sp-chat-wrap"><iframe class="sp-frame" title="${esc(v.title || "")}" sandbox="allow-scripts" referrerpolicy="no-referrer" src="/seat/api/made/${encodeURIComponent(v.id)}/view"></iframe></div>`);
    $app.querySelector(".sp-foot")?.remove();
  }

  function msgHtml(m) {
    const role = m.role === "seat" ? "seat" : m.role === "system" ? "system" : "bot"; // a "notice" line is a Bot line whose text is a key
    let text = m.text;
    if (role === "bot" && m.role === "notice") text = (S[lang].n || {})[m.text] ?? S.en.n[m.text] ?? t("generic");
    if (role === "system") {
      const s = m.status || "";
      if (s === "waiting") text = t("waitFor", { owner: owner() });
      else if (s === "approved") text = t("approved");
      else if (s === "denied") text = t("denied");
    }
    return `<div class="sp-msg ${role} ${role === "system" && m.status === "waiting" ? "waiting" : ""}">${esc(text)}</div>`;
  }
  function drawChat() {
    stopLive();
    const b = st.bot || {};
    const body = st.msgs.length ? st.msgs.map(msgHtml).join("") : `<div class="sp-msg system">${esc(t("empty"))}</div>`;
    const keep = $app.querySelector("#draft")?.value || "";
    shell("chat", `<div class="sp-head"><button type="button" class="sp-btn quiet" id="back">${esc(t("back"))}</button><span class="sp-grow sp-title">${esc(b.name || "")}</span>
      <button type="button" class="sp-btn quiet" id="out">${esc(t("signOut"))}</button></div>
      <p class="sp-banner" style="margin:.75rem 1rem 0">${esc(t("banner", { owner: owner() }))}</p>
      <div class="sp-chat-wrap"><div class="sp-chat" id="log" role="log">${body}</div>${err() ? `<div style="padding:0 1rem .5rem">${err()}</div>` : ""}
      <form class="sp-comp" id="f-send"><textarea id="draft" rows="1" maxlength="20000" aria-label="${esc(t("message"))}" placeholder="${esc(t("message"))}"></textarea>
        <button class="sp-btn primary" type="submit" ${st.busy ? "disabled" : ""}>${esc(t("send"))}</button></form></div>`);
    const d = $app.querySelector("#draft"); d.value = keep;
    const log = $app.querySelector("#log"); log.scrollTop = log.scrollHeight;
    // The foot (text size, language) is not needed inside a chat: keep the screen for the talk.
    $app.querySelector(".sp-foot")?.remove();
    startLive();
  }

  // ---- live updates: the seat's own stream if there is one, plus a slow check, so a lost stream never leaves a stale chat.
  function stopLive() { if (st.ev) { st.ev.close(); st.ev = null; } clearInterval(st.poll); st.poll = 0; }
  function startLive() {
    const id = st.bot && st.bot.id;
    try { st.ev = new EventSource("/seat/api/events"); st.ev.onmessage = () => refreshMsgs(id); st.ev.onerror = () => { if (st.ev) { st.ev.close(); st.ev = null; } }; } catch { /* poll only */ }
    st.poll = setInterval(() => refreshMsgs(id), 4000);
  }
  // The list views: a slow check plus the seat's own stream ("team", "made", "message" all mean fetch again).
  function startListLive() {
    try { st.ev = new EventSource("/seat/api/events"); st.ev.onmessage = () => softRefresh(); st.ev.onerror = () => { if (st.ev) { st.ev.close(); st.ev = null; } }; } catch { /* poll only */ }
    st.poll = setInterval(softRefresh, 10000);
  }
  let softBusy = false;
  async function softRefresh() {
    if (st.view !== "list" || softBusy) return;
    softBusy = true;
    try { await loadTab(st.tab); const f = document.activeElement; if (!f || f === document.body) { const keep = st.tab; if (st.view === "list" && st.tab === keep) drawList(); } } catch (e) { if (e.status === 401) { st.view = "login"; draw(); } } finally { softBusy = false; }
  }
  async function loadTab(tab) {
    if (tab === "bots") { const b = await api("GET", "/bots"); st.bots = Array.isArray(b) ? b : b.bots || []; if (st.me && st.me.see_waiting) { try { const w = await api("GET", "/waiting"); st.waiting = w.waiting || []; } catch { /* quiet */ } } }
    else if (tab === "today") st.today = await api("GET", "/today");
    else if (tab === "team") st.team = await api("GET", "/team");
    else if (tab === "made") { const m = await api("GET", "/made"); st.made = m.made || []; }
    try { st.me = await api("GET", "/me"); } catch { /* keep the old numbers */ }
  }
  async function refreshMsgs(id) {
    if (st.view !== "chat" || !st.bot || st.bot.id !== id) return;
    try {
      const r = await api("GET", `/bots/${encodeURIComponent(id)}/messages`);
      const list = Array.isArray(r) ? r : r.messages || [];
      if (JSON.stringify(list) === JSON.stringify(st.msgs)) return;
      st.msgs = list;
      const log = $app.querySelector("#log"); if (!log) return;
      const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 60;
      log.innerHTML = st.msgs.length ? st.msgs.map(msgHtml).join("") : `<div class="sp-msg system">${esc(t("empty"))}</div>`;
      if (atEnd) log.scrollTop = log.scrollHeight;
    } catch (e) { if (e.status === 401) { st.view = "login"; draw(); } else if (e.status === 404) { st.view = "list"; load(); } }
  }

  // ---- loading
  async function load() {
    try {
      st.me = await api("GET", "/me");
      if (st.me.notice_needed) { st.view = "notice"; st.err = ""; return draw(); }
      const b = await api("GET", "/bots");
      st.bots = Array.isArray(b) ? b : b.bots || [];
      st.waiting = [];
      if (st.me.see_waiting || st.me.role === "assistant") { try { const w = await api("GET", "/waiting"); st.waiting = Array.isArray(w) ? w : w.waiting || w.items || []; } catch { /* quiet */ } }
      st.view = "list"; st.err = "";
      try { st.today = await api("GET", "/today"); } catch { /* the Today count is a nicety */ }
    } catch (e) { st.view = e.status === 404 ? "off" : "login"; st.err = ""; }
    draw();
  }
  async function openBot(id) {
    st.bot = st.bots.find((b) => String(b.id) === String(id)); if (!st.bot) return;
    st.msgs = []; st.err = ""; st.note = ""; st.view = "chat"; draw();
    try { const r = await api("GET", `/bots/${encodeURIComponent(st.bot.id)}/messages`); st.msgs = Array.isArray(r) ? r : r.messages || []; } catch (e) { st.err = words(e); }
    if (st.view === "chat") drawChat();
  }

  // A Bot's picture may not load (it is served by the owner's app): the first letter stays. (An error does not bubble: listen while it falls.)
  $app.addEventListener("error", (e) => { const i = e.target; if (i && i.tagName === "IMG" && i.parentElement && i.parentElement.classList.contains("sp-face")) { const f = i.parentElement; f.textContent = (f.dataset.l || "?"); } }, true);

  // ---- events
  $app.addEventListener("click", async (e) => {
    const b = e.target.closest("button"); if (!b) return;
    if (b.dataset.tab) { st.tab = b.dataset.tab; st.err = ""; drawList(); try { await loadTab(st.tab); if (st.view === "list") drawList(); } catch (x) { if (x.status === 401) { st.view = "login"; draw(); } } return; }
    if (b.dataset.made) { const all = [...(st.made || []), ...((st.today && st.today.made) || [])]; st.viewing = all.find((m) => String(m.id) === String(b.dataset.made)) || { id: b.dataset.made, title: "" }; st.view = "viewer"; return draw(); }
    if (b.id === "vback" || b.id === "vclose") { st.view = "list"; st.viewing = null; return drawList(); }
    if (b.id === "seen") { try { await api("POST", "/today/seen"); st.today = await api("GET", "/today"); } catch { /* try again later */ } return drawList(); }
    if (b.dataset.bot) return openBot(b.dataset.bot);
    if (b.dataset.text) { setText(b.dataset.text); return draw(); }
    if (b.dataset.lang) { lang = b.dataset.lang; store.set("seat.lang", lang); document.documentElement.lang = lang; return draw(); }
    if (b.id === "back") { st.view = "list"; st.err = ""; return load(); }
    if (b.id === "out") { try { await api("POST", "/logout"); } catch { /* signed out anyway */ } st.me = null; st.view = "login"; st.err = ""; draw(); }
  });
  $app.addEventListener("keydown", (e) => { if (e.target.id === "draft" && e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); $app.querySelector("#f-send")?.requestSubmit(); } });
  $app.addEventListener("input", (e) => { if (e.target.id === "draft") { e.target.style.height = "auto"; e.target.style.height = Math.min(e.target.scrollHeight, 144) + "px"; } });
  $app.addEventListener("submit", async (e) => {
    e.preventDefault();
    const f = e.target.id;
    if (f === "f-login") {
      st.busy = true; st.err = "";
      try { await api("POST", "/login", { login: $app.querySelector("#lg").value.trim(), password: $app.querySelector("#pw").value }); st.busy = false; await load(); }
      catch (x) { st.busy = false; st.err = x.status === 429 ? t("locked") : x.status === 0 ? x.message : (code(x.data?.code) || t("badLogin")); st.view = "login"; draw(); }
    } else if (f === "f-join") {
      const a = $app.querySelector("#pw1").value, b = $app.querySelector("#pw2").value;
      if (a.length < 10) { st.err = t("short"); return draw(); }
      if (a !== b) { st.err = t("mismatch"); return draw(); }
      if (!$app.querySelector("#accept").checked) { st.err = t("noticeNeed"); return draw(); }
      st.busy = true; st.err = "";
      try { await api("POST", "/join", { token: st.joinToken, password: a, accepted: true }); st.busy = false; history.replaceState(null, "", "/seat"); await load(); }
      catch (x) { st.busy = false; st.err = x.status === 429 ? t("locked") : x.status === 0 ? x.message : (x.data?.code && x.data.code !== "bad_link" ? code(x.data.code) : t("badLink", { owner: t("ownerWord") })); draw(); }
    } else if (f === "f-notice") {
      if (!$app.querySelector("#accept").checked) { st.err = t("noticeNeed"); return draw(); }
      st.busy = true; st.err = "";
      try { await api("POST", "/accept", { accepted: true }); st.busy = false; await load(); }
      catch (x) { st.busy = false; st.err = x.status === 0 ? x.message : (code(x.data?.code) || t("noticeNeed")); draw(); }
    } else if (f === "f-send") {
      const box = $app.querySelector("#draft"), text = box.value.trim(); if (!text || st.busy) return;
      st.busy = true; st.err = "";
      st.msgs = [...st.msgs, { role: "seat", text, status: "sending" }]; box.value = ""; drawChat();
      try { const r = await api("POST", `/bots/${encodeURIComponent(st.bot.id)}/messages`, { text }); st.busy = false; st.note = r && r.busy ? t("busy") : ""; }
      catch (x) { st.busy = false; st.err = words(x); st.msgs = st.msgs.filter((m) => m.status !== "sending"); }
      if (st.view === "chat") { await refreshMsgs(st.bot.id); if (!$app.querySelector("#f-send")) return; drawChat(); const d = $app.querySelector("#draft"); if (st.err && d) d.value = text; }
    }
  });

  // ---- start: /seat/join#<token> shows the password form; anything else tries the saved session.
  // The token is after the #, so the browser never sends it in the address: it stays out of server and proxy logs. It is read once,
  // dropped from the address bar, and posted in the body.
  document.documentElement.lang = lang;
  if (location.pathname.replace(/\/+$/, "") === "/seat/join") {
    st.joinToken = decodeURIComponent(location.hash.replace(/^#/, "")).trim();
    history.replaceState(null, "", "/seat/join");
    if (st.joinToken) { st.view = "join"; draw(); } else { st.view = "login"; st.err = t("badLink", { owner: t("ownerWord") }); draw(); }
  } else { draw(); load(); }
})();
