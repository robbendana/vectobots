// Team seats, the owner's side: a "Seats" section in Settings. A seat is a trusted second person who signs in at /seat and talks to the Bots
// you share. Off until you switch it on. Endpoints: GET/PUT /api/seats..., see plans/TEAM-SEATS.md 2.6. Seat names are text, never HTML.
(() => {
  if (typeof MB === "undefined" || !MB.settingsTab) return;
  const esc = (x) => MB.esc(x);
  const D = {
    en: {
      title: "Team", lead: "Let a trusted person sign in and talk to the Bots you share. You stay the only owner and read every conversation.",
      on: "Allow team members", onSub: "Team Bots can see your files. Off signs everyone out.", noPlan: "Team is not part of your plan.", reasonDefault: "Team cannot be turned on right now.",
      summaryOff: "Off", summaryOn: "{n} of {max} used", add: "Add a team member", name: "Name", nameHelp: "Letters, numbers and spaces.", login: "Login name", role: "Role",
      guest: "Guest", assistant: "Assistant", guestHelp: "Talks to the shared Bots.", assistantHelp: "Also sees what needs you on them. Cannot answer.",
      bots: "Shared Bots", noBots: "No Bot can be shared yet.", cap: "Daily spend limit (USD). It is checked when a reply starts, so one long reply can end over.", make: "Make invite link", cancel: "Cancel",
      linkH: "Invite link for {name}", linkHelp: "Send it to them yourself. It works once and expires in 48 hours. It will not be shown again.", copy: "Copy link", copied: "Copied",
      full: "You have added every team member your plan allows.", none: "No team members yet.", invited: "Invited", active: "Active", locked: "Locked", removed: "Removed", unlock: "Clear lock", seen: "Last seen {when}", never: "Never signed in",
      spent: "{amt} today", newLink: "New invite link", remove: "Remove", removeAsk: "Remove {name}? They are signed out at once. You keep their conversations.", yes: "Remove team member",
      read: "Read", readH: "{name} and {bot}", noMsgs: "Nothing said yet.", close: "Close", saved: "Saved", problem: "Something went wrong. Try again.", retry: "Try again",
      asked: "Asked by {name}", you: "Team member", itsBot: "Bot", waitingNote: "A team member can never approve. Anything that needs approval comes to you, marked with their name.",
      grantsNote: "While a team member is talking to a Bot, your 30-minute and per-task approvals do not apply: every action asks you. Always-OK rules you wrote for that Bot still apply.",
      // Answers from the server, by code.
      jobNote: "Job note", jobNoteHelp: "A label for you and the team, such as \"accounts and client care\". It gives no rights.", seeWaiting: "Sees what needs you", seeWaitingHelp: "On their Bots only. They still cannot answer.",
      keysH: "AI keys", keysLead: "One account, one key per person, one bill.", keysHelp: "A cheap way is one pooled account (DeepSeek, OpenAI, Anthropic or Gemini, for example) with a separate key for each person. Paste this person's key once. It is stored on the server, never shown again, and used only for this person's own Bots, so their cost lands on their key. Without a key their own Bots do not run.", keyProvider: "AI provider", keyPaste: "Paste the key", keySave: "Save key", keyRemove: "Remove key", keySet: "Key saved", keyNone: "No key yet", keysOff: "Adding keys needs the server's encryption key first.",
      e_bad_provider: "That provider does not use a key.", e_bad_key: "That does not look like a key. Paste just the key.", e_key_refused: "The provider refused that key. Check it and try again.", e_key_unreachable: "Could not reach the provider to check the key. Nothing was saved.", e_no_master: "Adding keys needs the server's encryption key first.", n_no_key: "This person's own Bots need an AI key that you have not added yet.",
      shared: "Shared Bots", addOwn: "Make an existing Bot theirs", ownBots: "Own Bots", ownHelp: "Made for this person. Only they use them. They cannot change or delete them.", ownOf: "{name}'s Bot", noOwn: "No own Bots yet.",
      newBotFor: "New Bot for {name}", newBotName: "Bot name", newBotMake: "Make Bot", newBotHelp: "Made like any new Bot, on the same AI as a Bot you already share. It is theirs alone. No apps are switched on for this Bot.", unmarkOwn: "Make it a plain shared Bot",
      teamTotal: "Team spend today: {amt}", teamOpen: "Team page", teamTitle: "Team", teamLead: "Who is working, who needs you, and what each person spent today. You answer every approval.",
      rowWork1: "{n} Bot working", rowWorkN: "{n} Bots working", rowNeed1: "{n} needs you", rowNeedN: "{n} need you", stFree: "Free", stBusy: "Working", stWaiting: "Needs you", sysApproved: "Approved", sysDenied: "Not approved", forWho: "for {name}", since: "since {when}", openChat: "Open chat", readThread: "Read the conversation", waitingTotal: "{n} need you", nothingWaiting: "Nothing needs you.",
      noSeatsYet: "No team members yet. Add one in Settings, Team.", back: "Settings", noBotsYet: "No Bots shared yet.", askedBy: "asked by {name}", capOf: "{amt} of {cap}", notSignedIn: "Not signed in yet",
      k_pay: "a payment", k_send_message: "send a message", k_post_public: "post in public", k_laptop_control: "use the computer", k_deploy_prod: "go live", k_push_main: "change the main code", k_delete: "delete something", k_deploy_preview: "show a preview",
      k_push_branch: "save code changes", k_connector_write: "change an app", k_browser_submit: "send a form", k_routine_change: "change a routine", k_shell_risky: "run a command", k_other: "an approval",
      e_bad_job_note: "A job note is up to 60 letters, digits, spaces or commas.", e_bad_flag: "Something went wrong. Try again.", e_own_taken: "This Bot is another person's own Bot. Take it off their list first.", e_own_shared: "This Bot is shared with someone else. Remove that share first, then make it this person's own.",
      e_too_many_bots: "That person already has 20 Bots.", e_no_template: "Set up one Bot with an AI key first, then make a Bot like it for this person.",
      e_need_password: "Set an app password first. Team members need one, or anyone could open the app.", e_need_secure: "Team needs a secure (HTTPS) address, or a private network address.",
      e_turn_on_first: "Turn Team on first.", e_bad_name: "A name is 1 to 40 letters, digits or spaces.", e_bad_login_name: "A login is 3 to 32 letters, digits, dots, dashes or underscores.",
      e_bad_role: "Pick a role: guest or assistant.", e_bad_cap: "The daily limit must be a number of dollars from 0 to 10000.", e_seat_limit: "You have reached the number of team members your plan allows.",
      e_login_used: "That login is already used.", e_seat_not_found: "That team member was not found.", e_bot_not_found: "That Bot was not found.", e_say_enabled: "Something went wrong. Try again.", e_bot_ids_list: "Something went wrong. Try again.",
      e_share_missing: "This Bot does not exist.", e_share_head: "The head Bot can never be shared.", e_share_hidden: "A hidden Bot cannot be shared.", e_share_sprint: "A Sprint Bot cannot be shared.",
      e_share_plan: "This Bot uses a plan sign-in. A shared Bot must use an AI key.", e_share_nokey: "This Bot has no AI key set up.", e_share_noprice: "This Bot's model has no price, so a daily limit can't be kept.",
      n_unavailable: "The Bot was not available.", n_cap: "The team member reached its daily limit.", n_restart: "A server restart interrupted this.", n_stopped: "Stopped.", n_paused: "The Bot was paused by its monthly cap.",
    },
    es: {
      title: "Equipo", lead: "Deja que una persona de confianza entre y hable con los Bots que compartas. Tú sigues siendo la única persona dueña y lees toda conversación.",
      on: "Permitir integrantes", onSub: "Los Bots del equipo ven tus archivos. Apagar cierra todas las sesiones.", noPlan: "Equipo no forma parte de tu plan.", reasonDefault: "Ahora no se puede encender Equipo.",
      summaryOff: "Apagado", summaryOn: "{n} de {max} en uso", add: "Agregar un integrante", name: "Nombre", nameHelp: "Letras, números y espacios.", login: "Nombre de usuario", role: "Rol",
      guest: "Invitado", assistant: "Asistente", guestHelp: "Habla con los Bots compartidos.", assistantHelp: "También ve lo que te necesita en ellos. No puede responder.",
      bots: "Bots compartidos", noBots: "Todavía no hay Bots que se puedan compartir.", cap: "Límite diario de gasto (USD). Se revisa cuando empieza una respuesta, así que una respuesta larga puede terminar por encima.", make: "Crear enlace de invitación", cancel: "Cancelar",
      linkH: "Enlace de invitación para {name}", linkHelp: "Envíaselo tú. Funciona una vez y vence en 48 horas. No se volverá a mostrar.", copy: "Copiar enlace", copied: "Copiado",
      full: "Ya agregaste a todos los integrantes que permite tu plan.", none: "Todavía no hay integrantes.", invited: "Invitado", active: "Activo", locked: "Bloqueado", removed: "Quitado", unlock: "Quitar bloqueo", seen: "Última vez {when}", never: "Nunca ha entrado",
      spent: "{amt} hoy", newLink: "Nuevo enlace", remove: "Quitar", removeAsk: "¿Quitar a {name}? Se le cierra la sesión al instante. Conservas sus conversaciones.", yes: "Quitar integrante",
      read: "Leer", readH: "{name} y {bot}", noMsgs: "Todavía no hay nada.", close: "Cerrar", saved: "Guardado", problem: "Algo salió mal. Vuelve a intentar.", retry: "Reintentar",
      asked: "Pidió {name}", you: "Integrante", itsBot: "Bot", waitingNote: "Un integrante nunca aprueba. Todo lo que necesita aprobación te llega a ti, con su nombre.",
      grantsNote: "Mientras un integrante habla con un Bot, tus aprobaciones de 30 minutos o por tarea no cuentan: cada acción te pregunta. Las reglas de \"siempre sí\" que escribiste para ese Bot siguen valiendo.",
      jobNote: "Nota de trabajo", jobNoteHelp: "Una etiqueta para ti y el equipo, como \"cuentas y atención a clientes\". No da permisos.", seeWaiting: "Ve lo que te necesita", seeWaitingHelp: "Solo en sus Bots. Sigue sin poder responder.",
      keysH: "Llaves de IA", keysLead: "Una cuenta, una llave por persona, una factura.", keysHelp: "Una forma barata es una sola cuenta compartida (por ejemplo DeepSeek, OpenAI, Anthropic o Gemini) con una llave distinta para cada persona. Pega la llave de esta persona una sola vez. Se guarda en el servidor, no se vuelve a mostrar y se usa solo para los Bots propios de esta persona, así que su costo cae en su llave. Sin llave, sus Bots propios no se ejecutan.", keyProvider: "Proveedor de IA", keyPaste: "Pega la llave", keySave: "Guardar llave", keyRemove: "Quitar llave", keySet: "Llave guardada", keyNone: "Sin llave todavía", keysOff: "Para agregar llaves, el servidor necesita primero su llave de cifrado.",
      e_bad_provider: "Ese proveedor no usa llave.", e_bad_key: "Eso no parece una llave. Pega solo la llave.", e_key_refused: "El proveedor rechazó esa llave. Revísala e inténtalo de nuevo.", e_key_unreachable: "No se pudo contactar al proveedor para revisar la llave. No se guardó nada.", e_no_master: "Para agregar llaves, el servidor necesita primero su llave de cifrado.", n_no_key: "Los Bots propios de esta persona necesitan una llave de IA que todavía no agregaste.",
      shared: "Bots compartidos", addOwn: "Hacer suyo un Bot que ya existe", ownBots: "Bots propios", ownHelp: "Hechos para esta persona. Solo ella los usa. No puede cambiarlos ni borrarlos.", ownOf: "Bot de {name}", noOwn: "Todavía no hay Bots propios.",
      newBotFor: "Nuevo Bot para {name}", newBotName: "Nombre del Bot", newBotMake: "Crear Bot", newBotHelp: "Se crea como cualquier Bot nuevo, con la misma IA de un Bot que ya compartes. Es solo de esa persona. No tiene ninguna app activada.", unmarkOwn: "Dejarlo como Bot compartido",
      teamTotal: "Gasto del equipo hoy: {amt}", teamOpen: "Página del equipo", teamTitle: "Equipo", teamLead: "Quién trabaja, quién te necesita y cuánto gastó cada persona hoy. Tú respondes toda aprobación.",
      rowWork1: "{n} Bot trabajando", rowWorkN: "{n} Bots trabajando", rowNeed1: "{n} te necesita", rowNeedN: "{n} te necesitan", stFree: "Libre", stBusy: "Trabajando", stWaiting: "Te necesita", sysApproved: "Aprobado", sysDenied: "No aprobado", forWho: "para {name}", since: "desde {when}", openChat: "Abrir chat", readThread: "Leer la conversación", waitingTotal: "{n} te necesitan", nothingWaiting: "Nada te necesita.",
      noSeatsYet: "Todavía no hay integrantes. Agrega uno en Configuración, Equipo.", back: "Configuración", noBotsYet: "Todavía no hay Bots compartidos.", askedBy: "pidió {name}", capOf: "{amt} de {cap}", notSignedIn: "Aún no ha entrado",
      k_pay: "un pago", k_send_message: "enviar un mensaje", k_post_public: "publicar en público", k_laptop_control: "usar la computadora", k_deploy_prod: "publicar en vivo", k_push_main: "cambiar el código principal", k_delete: "borrar algo", k_deploy_preview: "mostrar una vista previa",
      k_push_branch: "guardar cambios de código", k_connector_write: "cambiar una app", k_browser_submit: "enviar un formulario", k_routine_change: "cambiar una rutina", k_shell_risky: "ejecutar un comando", k_other: "una aprobación",
      e_bad_job_note: "Una nota de trabajo tiene hasta 60 letras, números, espacios o comas.", e_bad_flag: "Algo salió mal. Vuelve a intentar.", e_own_taken: "Este Bot es el Bot propio de otra persona. Quítalo primero de su lista.", e_own_shared: "Este Bot se comparte con otra persona. Quita primero ese acceso y luego hazlo propio.",
      e_too_many_bots: "Esa persona ya tiene 20 Bots.", e_no_template: "Primero deja listo un Bot con clave de IA y luego crea uno igual para esta persona.",
      e_need_password: "Primero pon una contraseña de la app. Los integrantes la necesitan, o cualquiera podría abrir la app.", e_need_secure: "Equipo necesita una dirección segura (HTTPS) o una dirección de red privada.",
      e_turn_on_first: "Primero enciende Equipo.", e_bad_name: "Un nombre tiene de 1 a 40 letras, números o espacios.", e_bad_login_name: "Un usuario tiene de 3 a 32 letras, números, puntos, guiones o guiones bajos.",
      e_bad_role: "Elige un rol: invitado o asistente.", e_bad_cap: "El límite diario debe ser un número de dólares de 0 a 10000.", e_seat_limit: "Ya llegaste al número de integrantes que permite tu plan.",
      e_login_used: "Ese nombre de usuario ya está en uso.", e_seat_not_found: "No se encontró ese integrante.", e_bot_not_found: "No se encontró ese Bot.", e_say_enabled: "Algo salió mal. Vuelve a intentar.", e_bot_ids_list: "Algo salió mal. Vuelve a intentar.",
      e_share_missing: "Este Bot no existe.", e_share_head: "El Bot principal nunca se puede compartir.", e_share_hidden: "Un Bot oculto no se puede compartir.", e_share_sprint: "Un Bot de Sprint no se puede compartir.",
      e_share_plan: "Este Bot usa el acceso de un plan. Un Bot compartido debe usar una clave de IA.", e_share_nokey: "Este Bot no tiene clave de IA.", e_share_noprice: "El modelo de este Bot no tiene precio, así que no se puede mantener un límite diario.",
      n_unavailable: "El Bot no estaba disponible.", n_cap: "El integrante llegó a su límite diario.", n_restart: "Un reinicio del servidor lo interrumpió.", n_stopped: "Detenido.", n_paused: "El Bot estaba en pausa por su límite mensual.",
    },
  };
  const lang = () => ((document.documentElement.lang || navigator.language || "en").toLowerCase().startsWith("es") ? "es" : "en");
  // The app's t() when it has one (key "seats.<k>"), else this file's own table.
  const t = (k, v) => {
    let s = typeof MB.t === "function" ? MB.t("seats." + k, v) : null;
    if (s && s !== "seats." + k) return s;
    s = D[lang()][k] ?? D.en[k] ?? k;
    for (const n in v || {}) s = s.split(`{${n}}`).join(v[n]);
    return s;
  };
  // The same label as a chip, for places that lay out chips (the Waiting list).
  MB.askedChip = (q) => (q && q.askedBy && q.askedBy.name ? `<span class="mb-chip sa-asked-chip">${esc(t("asked", { name: q.askedBy.name }))}</span>` : "");
  MB.askedBy = (q) => (q && q.askedBy && q.askedBy.name ? ` <span class="sa-asked">· ${esc(t("asked", { name: q.askedBy.name }))}</span>` : "");

  let el = null, data = null, error = "", form = null, link = null, confirm = null, reading = null, busy = false, note = "", newBot = null;
  const inv = (r) => (r.invite && (r.invite.path || r.invite.url)) || r.invite_url || r.link || r.url || "";
  // The words for a server answer: by its code (EN or ES), else the plain problem line. The server's English is only a last resort.
  const fail = (e) => {
    let c = e && e.code && D.en["e_" + e.code] != null ? t("e_" + e.code, e.args || {}) : "";
    if (c && /^share_/.test(e.code) && e.args && e.args.name) c = `${e.args.name}: ${c}`;
    return c || (e && e.status && e.status < 500 && e.message && !e.code ? e.message : "") || t("problem");
  };
  const whyOf = (code, fallback) => (code && D.en["e_" + code] != null ? t("e_" + code) : fallback || "");
  // A line of a conversation as the owner reads it. A "notice" and a "system" line hold a key and a status: the words are chosen here.
  const lineText = (m) => (m.role === "notice" ? t("n_" + m.text) : m.role === "system" ? t(m.status === "approved" ? "sysApproved" : m.status === "denied" ? "sysDenied" : "stWaiting") : m.text);
  const money = (n) => `$${Number(n || 0).toFixed(2)}`;
  const ago = (ms) => { if (!ms) return t("never"); try { return MB.zone.fmt({ month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }, ms > 1e12 ? ms : ms * 1000); } catch { return new Date(ms).toLocaleString(); } };
  const sw = (on, attrs, label) => `<button type="button" class="switch ${on ? "on" : ""}" role="switch" aria-checked="${!!on}" aria-label="${esc(label)}" ${attrs}><span></span></button>`;
  const botList = () => (data && data.bots) || MB.bots().filter((b) => !b.primary && !b.hidden && !b.sprint && !b.project);
  const ok = (b) => b.shareable !== false;
  const checks = (sel, attr, list) => (list || botList()).length
    ? (list || botList()).map((b) => `<label class="sa-chk" ${ok(b) ? "" : `title="${esc(whyOf(b.why_code, b.why))}"`}><input type="checkbox" ${attr} value="${esc(b.id)}" ${sel.includes(String(b.id)) ? "checked" : ""} ${ok(b) || sel.includes(String(b.id)) ? "" : "disabled"} /><span>${esc(b.name)}${ok(b) || !b.why ? "" : ` <span class="mb-sub">· ${esc(whyOf(b.why_code, b.why))}</span>`}</span></label>`).join("")
    : `<p class="mb-sub">${esc(t("noBots"))}</p>`;
  const sharesOf = (s) => (s.bot_ids || s.shares || []).map((x) => String(x && x.id != null ? x.id : x));
  const ownOf = (s) => (s.own_bot_ids || []).map(String);
  const others = (s) => seatsOf().filter((x) => x.id !== s.id && x.status !== "removed");
  // A Bot that is another person's own is not offered here; a Bot another person shares can be shared again but not made "own".
  const takenOwn = (s) => others(s).flatMap(ownOf);
  const takenShare = (s) => others(s).flatMap(sharesOf);

  async function load() {
    try { data = await MB.api("GET", "/api/seats"); error = ""; } catch (e) { error = fail(e); }
    if (el && el.isConnected) paint();
  }
  const seatsOf = () => (data && data.seats) || [];
  const used = () => seatsOf().filter((s) => s.status !== "removed").length;
  const max = () => (data && (data.limit ?? data.seat_limit)) ?? 5;
  const botName = (id) => { const b = MB.bot(id) || botList().find((x) => String(x.id) === String(id)); return b ? b.name : String(id); };

  // One key per person. The page never has a key to show: the server says only which providers have one.
  function keysHtml(s) {
    const provs = (data && data.key_providers) || [], have = s.keys || [];
    if (!provs.length) return "";
    const rows = provs.map((p) => `<div class="sa-own"><span class="s-t">${esc(p.label)}</span> <span class="mb-chip">${esc(t(have.includes(p.id) ? "keySet" : "keyNone"))}</span>${have.includes(p.id) ? ` <button type="button" class="mb-btn sm ghost sa-b" data-sa="key-del" data-prov="${esc(p.id)}">${esc(t("keyRemove"))}</button>` : ""}</div>`).join("");
    const off = data && data.keys_ready === false;
    return `<div class="mb-row srow sa-keys"><div class="grow"><div class="s-t">${esc(t("keysH"))}</div><div class="s-t" style="font-weight:600">${esc(t("keysLead"))}</div><div class="mb-sub">${esc(t("keysHelp"))}</div>${rows}
      ${off ? `<p class="mb-sub">${esc(t("keysOff"))}</p>` : `<div class="sa-nb-row"><select class="mb-input s-select" id="kp-${esc(s.id)}" aria-label="${esc(t("keyProvider"))}">${provs.map((p) => `<option value="${esc(p.id)}">${esc(p.label)}</option>`).join("")}</select>
        <input class="mb-input s-in" id="kk-${esc(s.id)}" type="password" autocomplete="off" spellcheck="false" maxlength="500" placeholder="${esc(t("keyPaste"))}" aria-label="${esc(t("keyPaste"))}" />
        <button type="button" class="mb-btn primary sa-b" data-sa="key-save">${esc(t("keySave"))}</button></div>`}</div></div>`;
  }

  function seatHtml(s) {
    const own = ownOf(s), sel = sharesOf(s).filter((x) => !own.includes(x));
    const open = confirm === s.id;
    const status = s.locked ? t("locked") : t(s.status || "active");
    const hide = takenOwn(s);
    const bots = botList().filter((b) => !hide.includes(String(b.id)) && !own.includes(String(b.id)));
    const free = botList().filter((b) => ok(b) && !own.includes(String(b.id)) && !hide.includes(String(b.id)) && !takenShare(s).includes(String(b.id)));
    const ownRows = own.length ? own.map((id) => `<div class="sa-own"><span class="s-t">${esc(botName(id))}</span> <span class="mb-chip">${esc(t("ownOf", { name: s.name }))}</span>
        <button type="button" class="mb-btn sm ghost sa-b" data-sa="unown" data-bot="${esc(id)}">${esc(t("unmarkOwn"))}</button></div>`).join("") : `<p class="mb-sub">${esc(t("noOwn"))}</p>`;
    const mk = newBot && newBot.seat === s.id
      ? `<div class="sa-newbot"><label class="s-t" for="nb-${esc(s.id)}">${esc(t("newBotName"))}</label><div class="sa-nb-row"><input class="mb-input s-in" id="nb-${esc(s.id)}" data-sa="nb-name" maxlength="40" autocomplete="off" value="${esc(newBot.name)}" />
          <button type="button" class="mb-btn primary sa-b" data-sa="nb-make" ${busy || !newBot.name.trim() ? "disabled" : ""}>${esc(t("newBotMake"))}</button><button type="button" class="mb-btn ghost sa-b" data-sa="nb-cancel">${esc(t("cancel"))}</button></div>
          <div class="mb-sub">${esc(t("newBotHelp"))}</div>${newBot.error ? `<div class="st-warn" role="alert">${esc(newBot.error)}</div>` : ""}</div>`
      : `<div class="sa-add"><button type="button" class="mb-btn sm sa-b" data-sa="nb-open">${esc(t("newBotFor", { name: s.name }))}</button>${free.length ? `<select class="mb-input s-select" data-sa="own-add" aria-label="${esc(t("addOwn"))}"><option value="">${esc(t("addOwn"))}</option>${free.map((b) => `<option value="${esc(b.id)}">${esc(b.name)}</option>`).join("")}</select>` : ""}</div>`;
    return `<div class="d-card sa-seat" data-seat="${esc(s.id)}">
      <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(s.name)} <span class="mb-chip ${s.locked ? "bad" : ""}">${esc(status)}</span></div>
        <div class="mb-sub">${s.job_note ? `${esc(s.job_note)} · ` : ""}${esc(s.login || "")} · ${esc(s.last_seen_at ? t("seen", { when: ago(s.last_seen_at) }) : t("never"))}${s.spent_today_usd != null ? ` · ${esc(t("spent", { amt: money(s.spent_today_usd) }))}` : ""}</div></div>
        <div class="s-acts">${s.locked ? `<button type="button" class="mb-btn sm sa-b" data-sa="unlock">${esc(t("unlock"))}</button>` : ""}</div></div>
      <div class="mb-row srow"><label class="grow" for="jn-${esc(s.id)}"><div class="s-t">${esc(t("jobNote"))}</div><div class="mb-sub">${esc(t("jobNoteHelp"))}</div></label><div class="s-acts"><input class="mb-input s-in" id="jn-${esc(s.id)}" data-sa="note" maxlength="60" autocomplete="off" value="${esc(s.job_note || "")}" /></div></div>
      <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("seeWaiting"))}</div><div class="mb-sub">${esc(t("seeWaitingHelp"))}</div></div><div class="s-acts">${sw(!!s.see_waiting, 'data-sa="seewait"', t("seeWaiting"))}</div></div>
      <div class="mb-row srow sa-shares"><div class="grow"><div class="s-t">${esc(t("shared"))}</div><div class="sa-checks">${checks(sel, 'data-sa="share"', bots)}</div></div></div>
      <div class="mb-row srow sa-owns"><div class="grow"><div class="s-t">${esc(t("ownBots"))}</div><div class="mb-sub">${esc(t("ownHelp"))}</div>${ownRows}${mk}</div></div>
      ${keysHtml(s)}
      <div class="mb-row srow"><label class="grow" for="cap-${esc(s.id)}"><div class="s-t">${esc(t("cap"))}</div></label><div class="s-acts"><input class="mb-input s-in sa-cap" id="cap-${esc(s.id)}" data-sa="cap" type="number" min="0" step="0.5" inputmode="decimal" value="${esc(s.daily_cap_usd ?? "")}" /></div></div>
      <div class="mb-row srow sa-acts"><div class="grow"></div><div class="s-acts">
        ${sharesOf(s).length ? `<button type="button" class="mb-btn sm sa-b" data-sa="read">${esc(t("read"))}</button>` : ""}
        <button type="button" class="mb-btn sm sa-b" data-sa="invite">${esc(t("newLink"))}</button>
        <button type="button" class="mb-btn sm danger sa-b" data-sa="remove">${esc(t("remove"))}</button></div></div>
      ${open ? `<div class="st-confirm" role="alertdialog"><div class="st-confirm-text">${esc(t("removeAsk", { name: s.name }))}</div><div class="st-confirm-btns"><button type="button" class="mb-btn danger sa-b" data-sa="remove-yes">${esc(t("yes"))}</button><button type="button" class="mb-btn ghost sa-b" data-sa="remove-no">${esc(t("cancel"))}</button></div></div>` : ""}
      ${reading && reading.seat === s.id ? readHtml(s) : ""}
    </div>`;
  }
  function readHtml(s) {
    const bot = MB.bot(reading.bot);
    const rows = reading.msgs == null ? `<p class="mb-sub">…</p>` : reading.msgs.length ? reading.msgs.map((m) => `<div class="sa-m ${m.role === "seat" ? "seat" : ""}"><b>${esc(m.role === "seat" ? s.name : m.role === "bot" || m.role === "notice" ? (bot ? bot.name : t("itsBot")) : "")}</b> ${esc(lineText(m))}</div>`).join("") : `<p class="mb-sub">${esc(t("noMsgs"))}</p>`;
    const tabs = sharesOf(s).map((id) => { const b = MB.bot(id); return `<button type="button" class="mb-btn sm sa-b ${String(reading.bot) === String(id) ? "on" : ""}" data-sa="read-bot" data-bot="${esc(id)}">${esc(b ? b.name : id)}</button>`; }).join("");
    return `<div class="sa-read"><div class="sa-tabs">${tabs}<button type="button" class="mb-btn sm ghost sa-b" data-sa="read-x">${esc(t("close"))}</button></div><div class="sa-log">${rows}</div></div>`;
  }
  function formHtml() {
    const f = form;
    return `<div class="d-card sa-form"><div class="mb-card-head">${esc(t("add"))}</div>
      <div class="mb-row srow"><label class="grow" for="sa-name"><div class="s-t">${esc(t("name"))}</div><div class="mb-sub">${esc(t("nameHelp"))}</div></label><div class="s-acts"><input class="mb-input s-in" id="sa-name" data-f="name" maxlength="40" value="${esc(f.name)}" autocomplete="off" /></div></div>
      <div class="mb-row srow"><label class="grow" for="sa-login"><div class="s-t">${esc(t("login"))}</div></label><div class="s-acts"><input class="mb-input s-in" id="sa-login" data-f="login" maxlength="40" autocapitalize="none" spellcheck="false" value="${esc(f.login)}" autocomplete="off" /></div></div>
      <div class="mb-row srow"><label class="grow" for="sa-note"><div class="s-t">${esc(t("jobNote"))}</div><div class="mb-sub">${esc(t("jobNoteHelp"))}</div></label><div class="s-acts"><input class="mb-input s-in" id="sa-note" data-f="note" maxlength="60" value="${esc(f.note)}" autocomplete="off" /></div></div>
      <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("seeWaiting"))}</div><div class="mb-sub">${esc(t("seeWaitingHelp"))}</div></div><div class="s-acts">${sw(f.seeWaiting, 'data-sa="fwait"', t("seeWaiting"))}</div></div>
      <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("shared"))}</div><div class="sa-checks">${checks(f.bots, 'data-f="bot"', botList().filter((b) => !seatsOf().some((x) => x.status !== "removed" && ownOf(x).includes(String(b.id)))))}</div></div></div>
      <div class="mb-row srow"><label class="grow" for="sa-cap"><div class="s-t">${esc(t("cap"))}</div></label><div class="s-acts"><input class="mb-input s-in sa-cap" id="sa-cap" data-f="cap" type="number" min="0" step="0.5" inputmode="decimal" value="${esc(f.cap)}" /></div></div>
      ${f.error ? `<div class="st-warn" role="alert">${esc(f.error)}</div>` : ""}
      <div class="mb-row srow"><div class="grow"></div><div class="s-acts"><button type="button" class="mb-btn ghost sa-b" data-sa="fcancel">${esc(t("cancel"))}</button><button type="button" class="mb-btn primary sa-b" data-sa="fmake" ${busy || !f.name.trim() || !f.login.trim() ? "disabled" : ""}>${esc(t("make"))}</button></div></div></div>`;
  }
  function linkHtml() {
    return `<div class="d-card sa-link"><div class="mb-card-head">${esc(t("linkH", { name: link.name }))}</div>
      <div class="mb-row srow"><div class="grow"><div class="mb-sub">${esc(t("linkHelp"))}</div><input class="mb-input s-in sa-url" id="sa-url" readonly value="${esc(link.url)}" aria-label="${esc(t("copy"))}" /></div></div>
      <div class="mb-row srow"><div class="grow"></div><div class="s-acts"><button type="button" class="mb-btn primary sa-b" data-sa="copy">${esc(link.copied ? t("copied") : t("copy"))}</button><button type="button" class="mb-btn ghost sa-b" data-sa="lclose">${esc(t("close"))}</button></div></div></div>`;
  }

  function paint() {
    if (!el) return;
    if (error && !data) { el.innerHTML = `<div class="st-warn" role="alert">${esc(error)} <button type="button" class="mb-btn sm sa-b" data-sa="retry">${esc(t("retry"))}</button></div>`; return; }
    if (!data) { el.innerHTML = `<p class="mb-sub">…</p>`; return; }
    if (max() === 0) { el.innerHTML = `<div class="d-card"><div class="mb-row srow"><div class="grow"><div class="mb-sub">${esc(t("noPlan"))}</div></div></div></div>`; return; }
    const on = !!data.enabled;
    const reason = !on && data.can_enable === false ? whyOf(data.why_not_code, data.why_not) || t("reasonDefault") : "";
    const full = used() >= max();
    const list = seatsOf().filter((s) => s.status !== "removed").map(seatHtml).join("") || `<div class="d-card"><div class="mb-row srow"><div class="mb-sub">${esc(t("none"))}</div></div></div>`;
    el.innerHTML = `${note ? `<div class="st-warn" role="status">${esc(note)}</div>` : ""}${error ? `<div class="st-warn" role="alert">${esc(error)}</div>` : ""}
      <div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("on"))}</div><div class="mb-sub">${esc(t("onSub"))}</div>${MB.learn("team")}${reason ? `<div class="mb-sub sa-reason" role="status">${esc(reason)}</div>` : ""}</div>
        <div class="s-acts">${sw(on, 'data-sa="enable"', t("on"))}</div></div></div>
      ${on ? `${link ? linkHtml() : ""}${list}
        ${form ? formHtml() : `<div class="sa-add"><button type="button" class="mb-btn sa-b" data-sa="fopen" ${full ? "disabled" : ""}>${esc(t("add"))}</button>${full ? `<span class="mb-sub">${esc(t("full"))}</span>` : ""}</div>`}
        ${used() ? `<div class="sa-add"><button type="button" class="mb-btn sa-b" data-sa="team">${esc(t("teamOpen"))}</button><span class="mb-sub">${esc(t("teamTotal", { amt: money(data.team_spent_today_usd) }))}</span></div>` : ""}
        <p class="mb-sub sa-note">${esc(t("waitingNote"))}</p><p class="mb-sub sa-note">${esc(t("grantsNote"))}</p>` : ""}`;
    if (on && link && !link.shown) { link.shown = true; el.querySelector(".sa-link")?.scrollIntoView({ block: "nearest" }); }
  }

  async function act(fn) { try { await fn(); error = ""; } catch (e) { error = fail(e); } await load(); }
  const seatOf = (n) => seatsOf().find((s) => String(s.id) === String(n.closest("[data-seat]")?.dataset.seat));

  async function onClick(e) {
    const b = e.target.closest("[data-sa]"); if (!b) return;
    const a = b.dataset.sa, s = b.closest("[data-seat]") ? seatOf(b) : null;
    if (a === "retry") return load();
    if (a === "enable") return act(() => MB.api("PUT", "/api/seats/enabled", { enabled: !data.enabled }));
    if (a === "fopen") { form = { name: "", login: "", note: "", seeWaiting: false, bots: [], cap: "1", error: "" }; return paint(); }
    if (a === "fcancel") { form = null; return paint(); }
    if (a === "fwait") { form.seeWaiting = !form.seeWaiting; return paint(); }
    if (a === "team") return MB.openView("seatteam");
    if (a === "fmake") {
      busy = true; form.error = ""; paint();
      try {
        const r = await MB.api("POST", "/api/seats", { name: form.name.trim(), login: form.login.trim(), job_note: form.note.trim(), see_waiting: form.seeWaiting, bot_ids: form.bots, ...(String(form.cap).trim() === "" ? {} : { daily_cap_usd: Number(form.cap) || 0 }) });
        const u = inv(r);
        link = { name: form.name.trim(), url: /^https?:/.test(u) ? u : location.origin + u, copied: false };
        form = null; busy = false; return load();
      } catch (x) { busy = false; form.error = fail(x); return paint(); }
    }
    if (a === "copy") {
      const inp = el.querySelector("#sa-url");
      try { await navigator.clipboard.writeText(link.url); } catch { inp.select(); try { document.execCommand("copy"); } catch { /* the field is selected: copy by hand */ } }
      link.copied = true; return paint();
    }
    if (a === "lclose") { link = null; return paint(); }
    if (!s) return;
    if (a === "invite") return act(async () => { const r = await MB.api("POST", `/api/seats/${encodeURIComponent(s.id)}/invite`); const u = inv(r); link = { name: s.name, url: /^https?:/.test(u) ? u : location.origin + u, copied: false }; });
    if (a === "key-save") {
      const prov = el.querySelector(`#kp-${CSS.escape(String(s.id))}`), inp = el.querySelector(`#kk-${CSS.escape(String(s.id))}`);
      const key = inp ? inp.value.trim() : ""; if (!key || !prov) return;
      inp.value = ""; // the box is emptied at once: the page never keeps the key
      return act(() => MB.api("PUT", `/api/seats/${encodeURIComponent(s.id)}/key`, { provider: prov.value, key }));
    }
    if (a === "key-del") return act(() => MB.api("DELETE", `/api/seats/${encodeURIComponent(s.id)}/key/${encodeURIComponent(b.dataset.prov)}`));
    if (a === "nb-open") { newBot = { seat: s.id, name: "", error: "" }; return paint(); }
    if (a === "nb-cancel") { newBot = null; return paint(); }
    if (a === "nb-make") {
      busy = true; newBot.error = ""; paint();
      try { await MB.api("POST", `/api/seats/${encodeURIComponent(s.id)}/bots`, { name: newBot.name.trim() }); newBot = null; busy = false; return load(); }
      catch (x) { busy = false; newBot.error = fail(x); return paint(); }
    }
    if (a === "unown") return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { own_bot_ids: ownOf(s).filter((x) => x !== b.dataset.bot) }));
    if (a === "seewait") return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { see_waiting: !s.see_waiting }));
    if (a === "unlock") return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { clear_lock: true }));
    if (a === "remove") { confirm = s.id; return paint(); }
    if (a === "remove-no") { confirm = null; return paint(); }
    if (a === "remove-yes") { confirm = null; return act(() => MB.api("DELETE", `/api/seats/${encodeURIComponent(s.id)}`)); }
    if (a === "read" || a === "read-bot") {
      const bot = a === "read-bot" ? b.dataset.bot : sharesOf(s)[0];
      reading = { seat: s.id, bot, msgs: null }; paint();
      try { const r = await MB.api("GET", `/api/seats/${encodeURIComponent(s.id)}/threads/${encodeURIComponent(bot)}`); reading.msgs = Array.isArray(r) ? r : r.messages || []; } catch (x) { reading.msgs = []; error = fail(x); }
      return paint();
    }
    if (a === "read-x") { reading = null; return paint(); }
  }
  async function onChange(e) {
    const n = e.target, a = n.dataset.sa, f = n.dataset.f;
    if (f === "bot") { form.bots = [...el.querySelectorAll('.sa-form [data-f="bot"]:checked')].map((x) => x.value); return; }
    if (!a) return;
    const s = seatOf(n); if (!s) return;
    if (a === "note") return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { job_note: n.value.trim() }));
    if (a === "own-add") { if (!n.value) return; return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { own_bot_ids: [...ownOf(s), n.value] })); }
    if (a === "cap") return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { daily_cap_usd: Number(n.value) || 0 }));
    if (a === "share") { const ids = [...n.closest("[data-seat]").querySelectorAll('[data-sa="share"]:checked')].map((x) => x.value); return act(() => MB.api("PATCH", `/api/seats/${encodeURIComponent(s.id)}`, { bot_ids: [...ids, ...ownOf(s)] })); }
  }
  function onInput(e) {
    if (e.target.dataset.sa === "nb-name" && newBot) { newBot.name = e.target.value; const g = el.querySelector('[data-sa="nb-make"]'); if (g) g.disabled = busy || !newBot.name.trim(); return; }
    const f = e.target.dataset.f; if (!f || !form) return;
    if (f === "name") form.name = e.target.value; else if (f === "login") form.login = e.target.value; else if (f === "cap") form.cap = e.target.value; else if (f === "note") form.note = e.target.value; else return;
    const go = el.querySelector('[data-sa="fmake"]'); if (go) go.disabled = busy || !form.name.trim() || !form.login.trim();
  }

  // ---- The owner's Team page: every seat, each Bot it can use, who is busy or waiting, and spend. Approvals stay with the owner:
  // a waiting card opens the Bot's normal chat. Reading a conversation is the same read-only view as in Settings.
  let tel = null, tdata = null, terr = "", tread = null, ttimer = 0;
  const stateWords = { free: "stFree", busy: "stBusy", waiting: "stWaiting" };
  const kindWords = (k) => t("k_" + (D.en["k_" + k] != null ? k : "other"));
  async function tload() {
    try { tdata = await MB.api("GET", "/api/seats/team"); terr = ""; } catch (e) { terr = fail(e); }
    if (tel && tel.isConnected) tpaint(); else clearInterval(ttimer);
  }
  // "Ana · 2 Bots working, 1 needs you": the Bots that work, then the ones that need the owner.
  const rowSum = (s) => {
    const bs = s.bots || [], w = bs.filter((r) => r.state === "busy").length, n = bs.filter((r) => r.state === "waiting").length, parts = [];
    if (w) parts.push(t(w === 1 ? "rowWork1" : "rowWorkN", { n: w }));
    if (n) parts.push(t(n === 1 ? "rowNeed1" : "rowNeedN", { n }));
    return parts.length ? parts.join(", ") : t("stFree");
  };
  function botRow(s, r) {
    const b = r.bot, cards = r.cards || [];
    const who = r.for ? `${esc(t("forWho", { name: r.for }))}${r.since ? ` · ${esc(t("since", { when: ago(r.since) }))}` : ""}` : "";
    return `<div class="sa-tb" data-bot="${esc(b.id)}" data-seat="${esc(s.id)}"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(b.name)} ${b.own ? `<span class="mb-chip">${esc(t("ownOf", { name: s.name }))}</span>` : ""} <span class="mb-chip sa-st-${esc(r.state)}">${esc(t(stateWords[r.state] || "stFree"))}</span></div>
      ${who ? `<div class="mb-sub">${who}</div>` : ""}${cards.map((c) => `<div class="mb-sub sa-card"><b>${esc(c.title)}</b> · ${esc(kindWords(c.kind))}${c.asked_by ? ` · ${esc(t("askedBy", { name: c.asked_by }))}` : ""}</div>`).join("")}</div>
      <div class="s-acts">${cards.length ? `<button type="button" class="mb-btn sm primary sa-b" data-ta="chat" data-bot="${esc(b.id)}">${esc(t("openChat"))}</button>` : ""}<button type="button" class="mb-btn sm sa-b" data-ta="read" data-bot="${esc(b.id)}">${esc(t("read"))}</button></div></div>
      ${tread && tread.seat === s.id && String(tread.bot) === String(b.id) ? `<div class="sa-read"><div class="sa-log">${tread.msgs == null ? "<p class=\"mb-sub\">…</p>" : tread.msgs.length ? tread.msgs.map((m) => `<div class="sa-m"><b>${esc(m.role === "seat" ? s.name : m.role === "bot" || m.role === "notice" ? b.name : "")}</b> ${esc(lineText(m))}</div>`).join("") : `<p class="mb-sub">${esc(t("noMsgs"))}</p>`}</div></div>` : ""}</div>`;
  }
  function tpaint() {
    if (!tel) return;
    if (terr && !tdata) { tel.innerHTML = `<div class="st-warn" role="alert">${esc(terr)} <button type="button" class="mb-btn sm sa-b" data-ta="retry">${esc(t("retry"))}</button></div>`; return; }
    if (!tdata) { tel.innerHTML = `<p class="mb-sub">…</p>`; return; }
    const seats = tdata.seats || [];
    const head = `<div class="sa-thead"><div><div class="mb-sub">${esc(t("teamLead"))}</div><div class="s-t" style="margin-top:6px">${esc(tdata.waiting_total ? t("waitingTotal", { n: tdata.waiting_total }) : t("nothingWaiting"))}</div><div class="mb-sub">${esc(t("teamTotal", { amt: money(tdata.total_spent_today_usd) }))}</div></div></div>`;
    const body = seats.length ? seats.map((s) => `<div class="d-card sa-seat"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(s.name)} <span class="sa-sum">· ${esc(rowSum(s))}</span> <span class="mb-chip">${esc(t(s.status || "active"))}</span></div>
        <div class="mb-sub">${s.job_note ? `${esc(s.job_note)} · ` : ""}${esc(t("capOf", { amt: money(s.spent_today_usd), cap: money(s.daily_cap_usd) }))}</div></div></div>
        ${(s.bots || []).length ? s.bots.map((r) => botRow(s, r)).join("") : `<div class="mb-row srow"><div class="mb-sub">${esc(t("noBotsYet"))}</div></div>`}</div>`).join("") : `<div class="d-card"><div class="mb-row srow"><div class="mb-sub">${esc(t("noSeatsYet"))}</div></div></div>`;
    tel.innerHTML = `${terr ? `<div class="st-warn" role="alert">${esc(terr)}</div>` : ""}${head}${body}`;
  }
  async function tclick(e) {
    const b = e.target.closest("[data-ta]"); if (!b) return;
    if (b.dataset.ta === "retry") return tload();
    const row = b.closest("[data-seat]"), seat = row && row.dataset.seat, bot = b.dataset.bot;
    if (b.dataset.ta === "chat") return MB.openBot(bot);
    if (b.dataset.ta === "read") {
      if (tread && tread.seat === seat && String(tread.bot) === String(bot)) { tread = null; return tpaint(); }
      tread = { seat, bot, msgs: null }; tpaint();
      try { const r = await MB.api("GET", `/api/seats/${encodeURIComponent(seat)}/threads/${encodeURIComponent(bot)}`); tread.msgs = r.messages || []; } catch (x) { tread.msgs = []; terr = fail(x); }
      tpaint();
    }
  }
  MB.view({
    id: "seatteam", title: t("teamTitle"), order: 61, nav: false, saasOnly: true,
    render(host) {
      clearInterval(ttimer);
      if (MB.saas !== true) {
        tel = null;
        host.innerHTML = `<div class="mb-empty"><div class="t">${esc(t("teamTitle"))}</div><div class="s">${esc(t("noPlan"))}</div></div>`;
        return;
      }
      tel = host; tdata = null; terr = ""; tread = null;
      host.onclick = tclick; tpaint(); tload();
      ttimer = setInterval(() => {
        if (!tel || !tel.isConnected || MB.saas !== true || MB.state?.view !== "seatteam") {
          clearInterval(ttimer);
          return;
        }
        tload();
      }, 8000);
    },
  });
  MB.on && MB.on("waiting", () => { if (MB.saas === true && tel && tel.isConnected && MB.state?.view === "seatteam") tload(); });

  MB.settingsTab({
    id: "seats", title: t("title"), order: 60, lead: t("lead"),
    words: "team seats seat invite share own bots job note people asientos equipo invitar compartir bots propios",
    async summary() {
      if (MB.saas !== true) return "";
      try { const d = await MB.api("GET", "/api/seats"); if (!d.enabled) return t("summaryOff"); return t("summaryOn", { n: (d.seats || []).filter((s) => s.status !== "removed").length, max: d.limit ?? d.seat_limit ?? 5 }); } catch { return t("summaryOff"); }
    },
    render(host) {
      el = host; data = null; error = ""; form = null; link = null; confirm = null; reading = null; busy = false; newBot = null;
      host.onclick = onClick; host.onchange = onChange; host.oninput = onInput;
      paint(); load();
    },
  });
  MB.on && MB.on("settings", () => { if (el && el.isConnected && !form) load(); });
})();
