// MegaBots feature: the "Email and calendar" card on top of the Apps page.
// One place to connect one email and one calendar: Apple (soon), Google (Gmail + Google Calendar) or Microsoft (Outlook mail + calendar).
// There is no shared VectoBots app for Google or Microsoft: the user makes a small app of their own once (the steps and a task for a Bot
// are here), saves its client ID, then one Connect button signs in to email and calendar together.
// accounts.js draws the Apps page and calls MB.mailCard(host, data, ops) after every draw; this file only draws the card and uses
// accounts.js's own add / sign-in / sheet code through `ops`, so nothing is done twice. Keys stay on the server; this page never sees them.
// Every user-visible string is in T below (English and Mexican Spanish). To leave this feature out: remove its two tags in index.html
// (and the one hook line in accounts.js; with this file missing the hook does nothing).
(() => {
  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      title: "Email and calendar", setUp: "Set up",
      only: "Your Bots open email and calendar only when you ask.",
      provider: "Which service",
      apple: "Apple", google: "Google", microsoft: "Microsoft", soonTag: "Soon",
      subGoogle: "Gmail and Google Calendar, signed in together.",
      subMicrosoft: "Outlook mail and Outlook calendar, signed in together.",
      appleLead: "Apple iCloud mail and calendar are coming.", appleTell: "Tell me when it's ready", appleNoted: "Noted",
      // not set up
      needApp: "Set up your {app} app first",
      needBody: "{product} has no shared {app} app. You make a small one of your own, once. It takes about {n} minutes, and your Bot can do most of it.",
      askBot: "Ask {bot} to set it up", noBot: "Add a Bot first, then it can set this up for you.", byHand: "Do it by hand",
      showSteps: "The steps and the task for your Bot", stepsHead: "Steps", taskHead: "Task your Bot will run", copyTask: "Copy the task", copied: "Copied",
      // app key saved
      ready: "Your {app} app is ready.", connectGoogle: "Connect Gmail and Google Calendar", connectMicrosoft: "Connect Outlook mail and calendar",
      oneSign: "One sign-in covers email and calendar. {app} asks you to allow each box.",
      changeApp: "Change app key", newLine: "New. We have not signed in to Outlook ourselves yet. If it does not connect, tell your Bot.",
      // connected
      connected: "Connected", notSignedIn: "Not signed in", signAgain: "Sign in again", disconnect: "Disconnect", disconnected: "Disconnected",
      chooseBots: "Choose which Bots may use it", anotherAcct: "Add another account", labelPh: "Work, Personal...", labelFor: "Label for the other account", connectAnother: "Connect",
      email: "Email", calendar: "Calendar", noBots: "No Bots may use it yet", botsLine: "Bots: {list}",
      lv_read: "read", lv_draft: "read and draft", lv_change: "read, draft and change",
      // limit
      code_free_mail_limit: "Free includes one email and one calendar. Remove the one you have first, or switch to Pro to connect more.",
      freeLimit: "Free includes one email and one calendar. {name} already uses them. Remove it first, or switch to Pro to connect more.",
      busy: "Working...", wrong: "Something went wrong. Try again.",
      redirectIs: "Redirect address",
      words: "email calendar gmail outlook microsoft google icloud apple mail correo calendario",
    },
    es: {
      title: "Correo y calendario", setUp: "Configurar",
      only: "Tus Bots abren el correo y el calendario solo cuando tú se lo pides.",
      provider: "Qué servicio",
      apple: "Apple", google: "Google", microsoft: "Microsoft", soonTag: "Pronto",
      subGoogle: "Gmail y Google Calendar, con un solo inicio de sesión.",
      subMicrosoft: "Correo y calendario de Outlook, con un solo inicio de sesión.",
      appleLead: "El correo y el calendario de Apple iCloud llegan pronto.", appleTell: "Avísame cuando esté listo", appleNoted: "Anotado",
      needApp: "Primero configura tu app de {app}",
      needBody: "{product} no tiene una app compartida de {app}. Tú creas una pequeña, propia, una sola vez. Toma unos {n} minutos y tu Bot puede hacer casi todo.",
      askBot: "Pídele a {bot} que lo configure", noBot: "Primero agrega un Bot, y él puede configurarlo por ti.", byHand: "Hacerlo a mano",
      showSteps: "Los pasos y la tarea para tu Bot", stepsHead: "Pasos", taskHead: "Tarea que hará tu Bot", copyTask: "Copiar la tarea", copied: "Copiado",
      ready: "Tu app de {app} está lista.", connectGoogle: "Conectar Gmail y Google Calendar", connectMicrosoft: "Conectar correo y calendario de Outlook",
      oneSign: "Un solo inicio de sesión cubre correo y calendario. {app} te pide permitir cada casilla.",
      changeApp: "Cambiar la clave de la app", newLine: "Nuevo. Todavía no hemos iniciado sesión en Outlook nosotros mismos. Si no conecta, díselo a tu Bot.",
      connected: "Conectado", notSignedIn: "Sin sesión", signAgain: "Iniciar sesión otra vez", disconnect: "Desconectar", disconnected: "Desconectado",
      chooseBots: "Elegir qué Bots pueden usarlo", anotherAcct: "Agregar otra cuenta", labelPh: "Trabajo, Personal...", labelFor: "Etiqueta de la otra cuenta", connectAnother: "Conectar",
      email: "Correo", calendar: "Calendario", noBots: "Todavía ningún Bot puede usarlo", botsLine: "Bots: {list}",
      lv_read: "leer", lv_draft: "leer y redactar borradores", lv_change: "leer, redactar y cambiar",
      code_free_mail_limit: "Free incluye un correo y un calendario. Quita el que tienes primero, o cambia a Pro para conectar más.",
      freeLimit: "Free incluye un correo y un calendario. {name} ya los usa. Quítalo primero, o cambia a Pro para conectar más.",
      busy: "Trabajando...", wrong: "Algo salió mal. Inténtalo de nuevo.",
      redirectIs: "Dirección de redireccionamiento",
      words: "correo calendario gmail outlook microsoft google icloud apple email calendar",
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
  const fail = (err) => (err && err.code && T.en[`code_${err.code}`] ? t(`code_${err.code}`) : (err && err.message) || t("wrong"));

  // Microsoft's steps for the Apps sheet (accounts.js asks for them by app name).
  const stepsMicrosoft = ({ redirect, product }) => lang() === "es"
    ? `<ol class="ap-steps">
      <li>En el <a href="https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade/quickStartType~/null/sourceType/Microsoft_AAD_IAM" target="_blank" rel="noopener">centro de administración de Microsoft Entra</a>: Registros de aplicaciones, Nuevo registro. Nombre: {product}.</li>
      <li>Tipos de cuenta compatibles: <b>Cuentas en cualquier directorio de la organización y cuentas personales de Microsoft</b>. Autenticación, Agregar plataforma: <b>Aplicaciones móviles y de escritorio</b>, en "URI de redirección personalizados" esta dirección: <code class="ap-code">{redirect}</code>. Después, en la misma página, "Permitir flujos de cliente público": <b>Sí</b>.</li>
      <li>Permisos de API, Microsoft Graph, <b>permisos delegados</b>: Mail.Read, Mail.ReadWrite, Mail.Send, Calendars.ReadWrite, offline_access, openid, profile, email. Ninguno necesita consentimiento de administrador en una cuenta personal.</li>
      <li>No hace falta ningún secreto de cliente. Copia aquí el ID de aplicación (cliente) y deja el secreto vacío.</li></ol>`.replace("{redirect}", esc(redirect)).replace("{product}", esc(product))
    : `<ol class="ap-steps">
      <li>In the <a href="https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade/quickStartType~/null/sourceType/Microsoft_AAD_IAM" target="_blank" rel="noopener">Microsoft Entra admin center</a>: App registrations, New registration. Name: {product}.</li>
      <li>Supported account types: <b>Accounts in any organizational directory and personal Microsoft accounts</b>. Authentication, Add a platform: <b>Mobile and desktop applications</b>, and under "Custom redirect URIs" this address: <code class="ap-code">{redirect}</code>. Then, on the same page, "Allow public client flows": <b>Yes</b>.</li>
      <li>API permissions, Microsoft Graph, <b>delegated permissions</b>: Mail.Read, Mail.ReadWrite, Mail.Send, Calendars.ReadWrite, offline_access, openid, profile, email. None needs an administrator's consent on a personal account.</li>
      <li>No client secret is needed. Copy the Application (client) ID here and leave the secret empty.</li></ol>`.replace("{redirect}", esc(redirect)).replace("{product}", esc(product));
  MB.appSteps = { ...(MB.appSteps || {}), microsoft: stepsMicrosoft };

  // The task a Bot can run to build the app. A Bot never reads or types a secret (Google: the user pastes it; Microsoft: none is needed).
  const task = (provider, redirect) => {
    const p = MB.product || "VectoBots";
    if (provider === "google") return lang() === "es"
      ? `Prepara la app de Google para el inicio de sesión de ${p} (correo y calendario). Yo ya inicié sesión en Google Cloud en esta computadora. Haz cada paso; cambia solo lo que falte; di de cada paso "ya estaba bien" o "corregido".\n1. Crea o usa un proyecto de Google Cloud llamado ${p}.\n2. Activa las APIs gmail y calendar-json (.googleapis.com) y sus servicios MCP gmailmcp y calendarmcp. Si piden unirse al Workspace Developer Preview Program, dime.\n3. Google Auth Platform, Público: Externo y publicada (nunca en Prueba). Marca: nombre ${p}.\n4. Acceso a datos, agrega: gmail.readonly, gmail.compose, gmail.modify, calendar.calendarlist.readonly, calendar.events.freebusy, calendar.events.readonly (cada uno https://www.googleapis.com/auth/...).\n5. Clientes: un cliente de Aplicación web con la dirección de redireccionamiento ${redirect} y marcada "Usar este cliente para un agente de IA".\n6. NO crees, copies, leas ni escribas ningún secreto de cliente. Detente ahí y dime el ID de cliente. Yo pegaré el secreto aquí mismo.\nSi una página pide algo que no está en esta lista, descríbemelo y espera.`
      : `Set up the Google app for ${p}'s sign-in (email and calendar). I am already signed in to Google Cloud on this computer. Do every step; change only what is missing; report each step as "already right" or "fixed".\n1. Create or use a Google Cloud project called ${p}.\n2. Turn on the gmail and calendar-json APIs (.googleapis.com) and their MCP services gmailmcp and calendarmcp. If it asks to join the Workspace Developer Preview Program, tell me.\n3. Google Auth Platform, Audience: External and published (never Testing). Branding: app name ${p}.\n4. Data Access, add: gmail.readonly, gmail.compose, gmail.modify, calendar.calendarlist.readonly, calendar.events.freebusy, calendar.events.readonly (each https://www.googleapis.com/auth/...).\n5. Clients: a Web application client with the redirect address ${redirect} and "Use this client for an AI-powered agent" ticked.\n6. Do NOT create, copy, read out or type any client secret. Stop there and tell me the client ID. I will paste the secret into ${p} myself.\nIf a page asks for something not listed here, describe it to me and wait.`;
    return lang() === "es"
      ? `Prepara la app de Microsoft para el inicio de sesión de ${p} (correo y calendario de Outlook). Yo ya inicié sesión en Microsoft Entra (entra.microsoft.com) en esta computadora. Haz cada paso; cambia solo lo que falte; di de cada paso "ya estaba bien" o "corregido".\n1. Registros de aplicaciones, Nuevo registro. Nombre ${p}. Tipos de cuenta: cuentas en cualquier directorio de la organización y cuentas personales de Microsoft.\n2. Autenticación, Agregar plataforma: Aplicaciones móviles y de escritorio, URI de redirección personalizado ${redirect}. En la misma página, "Permitir flujos de cliente público": Sí.\n3. Permisos de API, Microsoft Graph, permisos delegados: Mail.Read, Mail.ReadWrite, Mail.Send, Calendars.ReadWrite, offline_access, openid, profile, email. No des consentimiento de administrador a nada más.\n4. NO crees ningún secreto de cliente: esta app no lo necesita. Detente ahí y dime el ID de aplicación (cliente).\nSi una página pide algo que no está en esta lista, descríbemelo y espera.`
      : `Set up the Microsoft app for ${p}'s sign-in (Outlook email and calendar). I am already signed in to Microsoft Entra (entra.microsoft.com) on this computer. Do every step; change only what is missing; report each step as "already right" or "fixed".\n1. App registrations, New registration. Name ${p}. Supported account types: accounts in any organizational directory and personal Microsoft accounts.\n2. Authentication, Add a platform: Mobile and desktop applications, custom redirect URI ${redirect}. On the same page, "Allow public client flows": Yes.\n3. API permissions, Microsoft Graph, delegated: Mail.Read, Mail.ReadWrite, Mail.Send, Calendars.ReadWrite, offline_access, openid, profile, email. Do not grant admin consent to anything else.\n4. Do NOT create any client secret: this app does not need one. Stop there and tell me the Application (client) ID.\nIf a page asks for something not listed here, describe it to me and wait.`;
  };

  const store = {
    get(k, d) { try { const v = JSON.parse(localStorage.getItem(k)); return v ?? d; } catch { return d; } },
    set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private window */ } },
  };

  // ---- state ----
  let last = null; // { host, data, ops }
  let picked = ""; // the provider chosen on the card, "" until the owner or the data decides
  let note = ""; // one plain line under the card's body: an error or the Free limit
  let busy = false;
  let labelOpen = false;
  let stepsOpen = false;
  let setupOpen = false; // the guided setup stays closed until the owner taps "Set up"
  let copied = false;

  const fam = (p, base) => !p.custom && (p.id === base || p.id.startsWith(`${base}-`));
  const isGoogle = (p) => fam(p, "gmail") || fam(p, "calendar");
  const isMicrosoft = (p) => fam(p, "outlook");

  // One entry per account: Google's Gmail and Calendar of one label are one account; each Outlook copy is one account.
  function accounts(data, provider) {
    if (provider === "microsoft") {
      return data.plugins.filter(isMicrosoft).map((p) => ({ key: p.id, label: p.label || "", items: [p], mail: p, cal: p }));
    }
    const by = new Map();
    for (const p of data.plugins.filter(isGoogle)) {
      const k = p.label || "";
      if (!by.has(k)) by.set(k, { key: `google:${k}`, label: k, items: [], mail: null, cal: null });
      const a = by.get(k);
      a.items.push(p);
      if (fam(p, "gmail")) a.mail = p; else a.cal = p;
    }
    return [...by.values()];
  }
  const appReady = (data, provider) => provider === "microsoft" ? !!data.microsoft?.clientId : !!(data.google?.clientId && data.google?.secretSet);
  const appName = (provider) => provider === "microsoft" ? "Microsoft" : "Google";
  const anyAccount = (data, provider) => accounts(data, provider).length > 0;
  const isConnected = (a) => a.items.some((p) => p.connected);

  // Free: one email and one calendar. The other service already uses them.
  function freeBlock(data, provider) {
    if (data.pro !== false) return "";
    const other = data.plugins.filter(provider === "google" ? isMicrosoft : isGoogle);
    if (!other.length || anyAccount(data, provider)) return "";
    return t("freeLimit", { name: other[0].name });
  }

  function botsLine(data, a) {
    const acc = a.items[0].access || {};
    const names = [];
    for (const b of MB.bots()) {
      const l = acc[b.id] || acc["*"] || "";
      if (l && l !== "none") names.push(`${esc(b.name)} (${esc(t(`lv_${l}`))})`);
    }
    return names.length ? t("botsLine", { list: names.join(", ") }) : t("noBots");
  }

  const chip = (label, on) => `<span class="ml-chip ${on ? "on" : ""}">${esc(label)} <span class="ml-chip-s">${esc(on ? t("connected") : t("notSignedIn"))}</span></span>`;

  function connectedBlock(data, provider) {
    return accounts(data, provider).map((a) => {
      const on = isConnected(a);
      const all = a.items.every((p) => p.connected);
      const who = a.items.find((p) => p.account)?.account || "";
      const name = `${appName(provider)}${a.label ? ` · ${a.label}` : ""}`;
      const chips = provider === "google" ? chip(t("email"), !!a.mail?.connected) + chip(t("calendar"), !!a.cal?.connected) : chip(t("email"), !!a.mail?.connected) + chip(t("calendar"), !!a.mail?.connected);
      return `<div class="ml-acct">
        <div class="ml-who"><span class="ml-name">${esc(name)}</span>${who ? `<span class="ml-small st-cut">${esc(who)}</span>` : ""}<span class="${all ? "ap-ok" : "ap-need"}">${esc(all ? t("connected") : on ? t("signAgain") : t("notSignedIn"))}</span></div>
        <div class="ml-chips">${chips}</div>
        ${on ? `<p class="ml-bots">${botsLine(data, a)}</p>` : ""}
        <div class="ml-acts">
          ${!all ? `<button type="button" class="mb-btn primary sm" data-ml="signin" data-key="${esc(a.key)}">${esc(t("signAgain"))}</button>` : ""}
          <button type="button" class="mb-btn sm" data-ml="bots" data-key="${esc(a.key)}">${esc(t("chooseBots"))}</button>
          ${on ? `<button type="button" class="mb-btn danger sm" data-ml="disconnect" data-key="${esc(a.key)}">${esc(t("disconnect"))}</button>` : ""}
        </div></div>`;
    }).join("");
  }

  function setupBlock(data, provider, ops) {
    const name = appName(provider);
    const lead = MB.bots()[0] || null;
    const redirect = `${location.origin}/oauth/callback`;
    const text = task(provider, redirect);
    const steps = provider === "microsoft" ? stepsMicrosoft({ redirect, product: MB.product || "" }) : ops.steps?.("google") || "";
    return `<div class="ml-guide"><h5 class="ml-h">${esc(t("needApp", { app: name }))}</h5>
      <p>${esc(t("needBody", { product: MB.product || "VectoBots", app: name, n: 20 }))}</p>
      <div class="ml-acts">${lead ? `<button type="button" class="mb-btn primary" data-ml="ask" data-p="${provider}">${esc(t("askBot", { bot: lead.name }))}</button>` : `<span class="ml-small">${esc(t("noBot"))}</span>`}
        <button type="button" class="mb-btn" data-ml="hand" data-p="${provider}">${esc(t("byHand"))}</button></div>
      <details class="more ml-steps" ${stepsOpen ? "open" : ""}><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>${esc(t("showSteps"))}</span></summary><div class="more-b">
        <h6 class="ml-h2">${esc(t("stepsHead"))}</h6>${steps}
        <h6 class="ml-h2">${esc(t("taskHead"))}</h6><pre class="ml-task">${esc(text)}</pre>
        <div class="ml-acts"><button type="button" class="mb-btn sm" data-ml="copy" data-p="${provider}">${esc(copied ? t("copied") : t("copyTask"))}</button></div></div></details></div>`;
  }

  function readyBlock(data, provider, blocked) {
    const name = appName(provider);
    const has = anyAccount(data, provider);
    const connectLabel = provider === "microsoft" ? t("connectMicrosoft") : t("connectGoogle");
    const first = has ? "" : `<div class="ml-ready"><p>${esc(t("ready", { app: name }))} ${esc(t("oneSign", { app: name }))}</p>
      <div class="ml-acts"><button type="button" class="mb-btn primary" data-ml="connect" data-p="${provider}" ${blocked || busy ? "disabled" : ""}>${esc(connectLabel)}</button>
      <button type="button" class="mb-btn sm" data-ml="hand" data-p="${provider}">${esc(t("changeApp"))}</button></div></div>`;
    const more = has && data.pro !== false ? `<div class="ml-more">${labelOpen
      ? `<form class="ml-form" data-ml-form="${provider}"><input class="mb-input" name="label" maxlength="30" placeholder="${esc(t("labelPh"))}" aria-label="${esc(t("labelFor"))}" autocomplete="off" />
         <button class="mb-btn primary sm">${esc(t("connectAnother"))}</button></form>`
      : `<button type="button" class="mb-btn sm" data-ml="another">${esc(t("anotherAcct"))}</button>`}</div>` : "";
    return first + more;
  }

  function appleBlock(data) {
    const noted = Array.isArray(data.interest) && data.interest.includes("icloud");
    return `<div class="ml-guide"><p>${esc(t("appleLead"))}</p>
      <div class="ml-acts"><button type="button" class="mb-btn" data-ml="tell" ${noted ? "disabled" : ""}>${esc(noted ? t("appleNoted") : t("appleTell"))}</button></div></div>`;
  }

  function paint() {
    if (!last) return;
    const { host, data, ops } = last;
    host.querySelectorAll(".ml-card").forEach((n) => n.remove());
    const wrap = host.querySelector(".ap");
    if (!wrap) return;
    // The provider shown: the owner's pick, else the one that has an account, else Google.
    const provider = picked || (anyAccount(data, "microsoft") && !anyAccount(data, "google") ? "microsoft" : store.get("mb-mail-provider", "") || "google");
    const sub = provider === "microsoft" ? t("subMicrosoft") : provider === "google" ? t("subGoogle") : "";
    let body = "", closed = false;
    if (provider === "apple") body = appleBlock(data);
    else {
      const blocked = freeBlock(data, provider);
      const has = anyAccount(data, provider);
      body = (has ? connectedBlock(data, provider) : "");
      if (blocked) body += `<p class="ml-limit" role="status">${esc(blocked)}</p>`;
      else if (appReady(data, provider)) body += readyBlock(data, provider, false);
      else if (!has && setupOpen) body += setupBlock(data, provider, ops);
      else if (!has) { closed = true; body += `<div class="ml-acts"><button type="button" class="mb-btn" data-ml="setup" data-p="${provider}">${esc(t("setUp"))}</button></div>`; }
    }
    const seg = ["apple", "google", "microsoft"].map((p) =>
      `<button type="button" role="radio" aria-checked="${p === provider}" class="${p === provider ? "on" : ""}" data-ml="pick" data-p="${p}">${esc(t(p))}${p === "apple" ? ` <span class="ml-soon">${esc(t("soonTag"))}</span>` : ""}</button>`).join("");
    const untested = provider === "microsoft" ? `<p class="ml-small ml-new">${esc(t("newLine"))}</p>` : "";
    const el = document.createElement("section");
    el.className = "ml-card";
    el.setAttribute("aria-label", t("title"));
    el.innerHTML = `<h4 class="ap-h ml-title">${esc(t("title"))}</h4>
      <p class="ml-only">${esc(t("only"))}</p>
      <div class="mb-seg ml-seg" role="radiogroup" aria-label="${esc(t("provider"))}">${seg}</div>
      ${sub && !closed ? `<p class="ml-sub">${esc(sub)}</p>` : ""}
      ${body}${untested}
      ${note ? `<p class="st-error ml-note" role="alert">${esc(note)}</p>` : ""}`;
    const anchor = wrap.querySelector(".ap-ih") || wrap.querySelector(".ap-sec-top");
    if (anchor) anchor.after(el); else wrap.prepend(el);
    wire(el);
  }

  async function run(fn, done) {
    if (busy) return;
    busy = true;
    note = "";
    paint();
    try { await fn(); if (done) MB.toast(done); } catch (err) { note = fail(err); }
    busy = false;
    // accounts.js reloads and draws again (which calls this file's hook); on an error that reload also keeps `note`.
    if (last) last.ops.reload(); else paint();
  }

  function wire(el) {
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-ml]");
      if (!b || !last) return;
      const { data, ops } = last;
      const act = b.dataset.ml;
      const p = b.dataset.p;
      if (act === "setup") { setupOpen = true; return paint(); }
      if (act === "pick") { picked = p; note = ""; stepsOpen = false; setupOpen = false; store.set("mb-mail-provider", p); return paint(); }
      if (act === "another") { labelOpen = true; paint(); el.querySelector("[data-ml-form] input")?.focus(); return; }
      if (act === "tell") {
        MB.api("POST", "/api/plugins/interest", { id: "icloud" }).catch(() => {});
        data.interest = [...new Set([...(Array.isArray(data.interest) ? data.interest : []), "icloud"])];
        return paint();
      }
      if (act === "ask") { const bot = MB.bots()[0]; if (!bot) return; MB.closeApps?.(); return void MB.draftTo(bot.id, task(p, `${location.origin}/oauth/callback`)); }
      if (act === "hand") { const key = p === "microsoft" ? (accounts(data, "microsoft")[0]?.key || "new:outlook") : "new:google"; return ops.open(key); }
      if (act === "copy") {
        const done = () => { copied = true; paint(); setTimeout(() => { copied = false; paint(); }, 1800); };
        try { navigator.clipboard.writeText(task(p, `${location.origin}/oauth/callback`)).then(done, () => {}); } catch { /* no clipboard: the text is on the page to select */ }
        return;
      }
      if (act === "bots") return ops.open(b.dataset.key);
      if (act === "connect") return run(() => connect(data, ops, p, ""));
      if (act === "signin") {
        const a = findAccount(data, b.dataset.key);
        const id = a?.items.find((x) => !x.connected)?.id || a?.items[0].id;
        return run(() => ops.signIn(id));
      }
      if (act === "disconnect") {
        const a = findAccount(data, b.dataset.key);
        return run(() => Promise.all((a?.items || []).map((x) => MB.api("POST", `/api/plugins/${encodeURIComponent(x.id)}/disconnect`))), t("disconnected"));
      }
    });
    el.addEventListener("submit", (e) => {
      const f = e.target.closest("[data-ml-form]");
      if (!f || !last) return;
      e.preventDefault();
      const label = (f.elements.label.value || "").trim();
      if (!label) return;
      labelOpen = false;
      run(() => connect(last.data, last.ops, f.dataset.mlForm, label));
    });
  }

  function findAccount(data, key) {
    return [...accounts(data, "google"), ...accounts(data, "microsoft")].find((a) => a.key === key) || null;
  }

  // Adds what is missing for this account (Gmail and Calendar, or Outlook), then signs in once.
  async function connect(data, ops, provider, label) {
    const have = accounts(data, provider).find((a) => a.label === label);
    const ids = [];
    const want = provider === "microsoft" ? ["outlook"] : ["gmail", "calendar"];
    for (const c of want) {
      const existing = have?.items.find((p) => p.id === c || p.id.startsWith(`${c}-`));
      if (existing) { ids.push(existing.id); continue; }
      const r = await ops.addOne(c, label);
      ids.push(r.id || c);
    }
    await ops.signIn(ids[0]); // Leaves the page: Google or Microsoft opens, then comes back to Apps.
  }

  // accounts.js calls this after every draw of the Apps page.
  MB.mailCard = (host, data, ops) => {
    last = { host, data, ops };
    paint();
  };
  MB.mailWords = () => T.en.words + " " + T.es.words;
})();
