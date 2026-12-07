// MegaBots feature: Code (VectoCode). A list of projects, then three panes for one project: the Team (six roles with Bot faces), the Team chat
// (the project's group chat) and the Artifacts (To decide, Changes, Preview, Environment, Deploy). Bots never deploy or merge: only a tap here does.
// The server routes are /api/vc/... (docs/vectocode-build-contract.md). Settings, Environment, Deploy, Where it runs, Context, Max mode and Usage are drawn
// by features/code-parts.js (MB.codeParts); a plain note shows where a part is missing. Words go through t(): English and Spanish, short and plain.
(() => {
  "use strict";
  const { esc } = MB;

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es", else English. Callers escape any vars they pass in. ----
  const T = {
    en: {
      stLabel: "Steps", stDesign: "Design", stBuild: "Build", stReview: "Review", stDeploy: "Deploy", stDone: "Done", stNow: "Now", stNext: "Next", stYou: "You", 
      wrongTry: "That didn't work. Try again.", aBot: "A Bot", justNow: "Just now", agoMin: "{n} min ago", agoH: "{n} h ago", agoD: "{n} days ago",
      loading: "Loading…", couldNotLoad: "Could not load this", tryAgain: "Try again", notAvail: "Not available yet", partNA: "{title} will show here.", partFail: "This part failed to load.", pageFail: "This page failed to load.",
      newProject: "New project", leadLine: "Build software with a team of Bots. You decide what goes out.", openingProjects: "Opening your projects…",
      noProjects: "No projects yet", noProjectsSub: "Start one from a project on GitHub, or start empty.", notOnGh: "Not on GitHub yet", teamReady: "Team ready", setupTeamShort: "Set up the team", nToDecide: "{n} to decide",
      backProjects: "Back to projects", name: "Name", namePh: "Customer portal", startFrom: "Start from", createProject: "Create project", cancel: "Cancel",
      lookingGh: "Looking for your GitHub projects…", startEmpty: "Start empty", startEmptySub: "No code yet. The team starts from nothing.",
      ghNA: "Your GitHub projects are not available right now. You can still start empty.", ghNone: "No GitHub projects yet. Connect GitHub in Apps to start from one.", needName: "Give the project a name.",
      team: "Team", teamChat: "Team chat", artifacts: "Artifacts", show: "Show", msgPh: "Message the team, or @ a Bot", maxTitle: "Max mode: more helpers, a cost cap", msgAria: "Message the team", send: "Send", copyCode: "Copy code", seeChange: "See what changed in this file",
      setUpTeam: "Set up your team", thing1: "1 thing to decide", thingN: "{n} things to decide", nothingWaiting: "Nothing is waiting on you", project: "Project", projAria: "Project: {name}. Change project",
      settings: "Settings", backSet: "Back to settings", deploy: "Deploy", needsYou: "Needs you", working: "Working", ready: "Ready", resizeTeam: "Resize the team", hideTeam: "Hide the team", hideArt: "Hide the project pane", openTeam: "Open the team", foldTeam: "Fold the team to faces", openArt: "Open the project panel", foldArt: "Fold the project panel to the edge",
      nobodyYet: "nobody yet", nobodyYetCap: "Nobody yet", openTeamAria: "{label}: {names}. Open the team", openingTeam: "Opening the team…",
      hereTeam: "Here is your team", fixRed: "Fix the red line first. Then tap Looks good.", fillJobs: "Some jobs have nobody yet. Fill them, then tap Looks good.",
      matched: "{lead} matched your Bots to the jobs. Check them, then tap Looks good.", theLead: "The Lead", looksGood: "Looks good", choose: "Choose", chooseFor: "Choose for {label}",
      dragTitle: "Drag onto a job", yourBots: "Your Bots. Drag one onto a job, or tap Choose.", noBots: "No Bots yet", noBotsSub: "Add a Bot, then give it a job.", autofill: "Auto-fill",
      roleErr: "That job cannot be given to this Bot.", talkTo: "Talk to the team", fullReview: "Open the full review", viewApproved: "Approved. The Bot hears in a few seconds.", viewSent: "Sent. The Bot will publish a new version.", backList: "Back to the list", viewTaken: "Taken back. Nothing was sent.", viewLate: "It is too late to take it back.", waitOne: "{by} needs your OK", waitMany: "{n} things need your OK", waitOpen: "Open", addSecond: "Add a second Bot", addSecondSub: "The team chat needs two Bots or more. Add one, then the chat opens here.", newBot: "New Bot",
      openingChat: "Opening the team chat…", noMsgs: "No messages yet", noMsgsSub: "Say what you want to build. The Lead answers first.", addSecondPh: "Add a second Bot to write here",
      role_lead: "Lead", role_designer: "Designer", role_builder: "Builder", role_reviewer: "Reviewer", role_tester: "Tester", role_red_team: "Red Team",
      rd_lead: "Plans the work and keeps the team on track", rd_designer: "Draws how it looks", rd_builder: "Writes the code", rd_reviewer: "Reads the code for bugs before you see it", rd_tester: "Uses it like a visitor and shows proof", rd_red_team: "Tries to break it: odd cases, safety, privacy",
      tab_files: "Artifacts", tabName_files: "What the Bots made for this project", tab_decide: "Decide", tab_changes: "Changes", tab_preview: "Preview", tab_env: "Setup", tab_deploy: "Deploy", tab_hood: "Under the hood", tabName_decide: "To decide", tabName_env: "Ready to build?", artAria: "Artifacts", paneTitle: "Project",
      lookingFiles: "Looking for what the Bots made…", noFiles: "Nothing made yet", noFilesSub: "Boards, documents, sheets and pictures the Bots make for this project show up here.",
      files1: "1 thing the Bots made", filesN: "{n} things the Bots made", openThing: "Open {title}", attached: "Attached to the project",
      k_board: "Board", k_doc: "Document", k_sheet: "Sheet", k_pic: "Picture", k_slides: "Slides", k_page: "Web page", k_dash: "Dashboard", k_wb: "Whiteboard", k_file: "File",
      s_review: "Waiting for you", s_approved: "Approved", s_changes: "Changes asked for", s_rejected: "Rejected",
      partNeeds: "It needs this", partHostPlans: "Set up with Bots",
      turnOnDetails: "Turn on Show details, then open Under the hood, then History and Proposals.",
      lookingDecide: "Looking for things to decide…", nothingDecide: "Nothing to decide", nothingDecideSub: "When the team has something for you, it shows here.", decided: "Decided",
      done_approved: "Approved", done_changes: "Changes asked for", done_rejected: "Rejected", sentTeam: "Sent to the team",
      kind_run: "Run a command", runWill: "Keys are hidden in what it prints. Allow only commands you trust.", runOnlyOnce: "This one uses a key for your code or your host, so it can only be allowed just this once.", fCmd: "Command", fKeys: "Keys it may use", fNoKeys: "None", fAskedBy: "Asked by", fSays: "{by} says", runOnce: "Just this once", runToday: "Today", runAlways: "Always for this project", runHint: "Today lasts until midnight. Always can be taken back in Settings, under Keys and apps.", readingRun: "Reading the card…", changeRecord: "Approving only records your OK. It does not publish or push anything.", kind_change: "Change", kind_design: "Design", kind_plan: "Plan", kind_deploy: "Deploy", kind_merge: "Merge", kind_revert: "Undo", kind_rollback: "Go back", kindRequest: "Request",
      method_squash: "as one step", method_merge: "keeping every step", method_rebase: "replaying each step on top",
      mergeWill: "Merge proposal #{n} into the main line, {how}. It still stops if the checks fail.", mergeTitle: "Merge proposal #{n}?", mergeYes: "Yes, merge #{n}",
      undoWill: "Undo the change {sha} by adding a new step. Nothing is erased and nothing is sent to GitHub.", undoTitle: "Undo change {sha}?", undoYes: "Yes, undo {sha}",
      rbNamed: "{target} version from {when}", rbPlain: "earlier version from {when}", rbNone: "an earlier version", anEarlierTime: "an earlier time",
      rbWill: "Go back to the {nm}. This makes a new branch on GitHub with that version's files. The main line is not touched.", rbWillMain: "Go back to the {nm}. This puts that version's files on GitHub's main line, on top of everything there now. Nothing is erased. If your site is linked to GitHub, it goes live.", rbTitle: "Go back to an earlier version?", rbYes: "Yes, go back",
      depWillGh: "Send your work to a new branch on GitHub. You merge it yourself.", depWillMain: "Put your work on GitHub's main line. If your site is linked to GitHub, it goes live.", depWill: "Send your work to {to}.", depTitle: "Deploy to {to}?", depYes: "Yes, deploy to {to}",
      unknownWill: "{by} asked for something this screen does not know how to do, so it cannot be approved here. Ask for changes or reject it.",
      chk_passing: "Passing", chk_failing: "Failing", chk_running: "Still running", chk_none: "None yet", chk_unknown: "Could not read",
      readingFrom: "Reading it from {src}…", srcProject: "the project", couldntRead: "Could not read it. Check before you approve.",
      fTitle: "Title on GitHub", noTitle: "(no title)", fFromTo: "From and to", fromInto: "{a} into {b}", fFiles: "Files", file1: "1 file", fileN: "{n} files", fVersion: "Version", fChecks: "Checks", fState: "State", merged: "Already merged", closed: "Closed", fChange: "The change", fEarlier: "Earlier version", earlierW: "earlier",
      changesAsk: "What should change? (needed)", whyOpt: "Why? (optional)", changesPh: "Tell the team what to change", reasonPh: "A short reason", sendChanges: "Send changes", reject: "Reject",
      ifApprove: "If you approve", proposedBy: "Proposed by {by}", openPreview: "Open the preview", seeChanges: "See the changes",
      confirmNote: "Nothing happens until you tap the button. Cancel leaves it as it is.", workingDots: "Working…", approve: "Approve", askChanges: "Ask for changes", writeChange: "Write what should change first.",
      fromLine: "From line {n}", added: "Added", removed: "Removed", unchanged: "Unchanged", noLines: "No lines to show.",
      comparing: "Comparing the files…", noChanges: "No changes yet", noChangesSub: "When the Builder changes files, they show here.", noRepo: "This project has no repo, so there is nothing to compare yet.",
      filesChanged1: "1 file changed", filesChangedN: "{n} files changed", lnAdd1: "1 line added, {d} removed", lnAddN: "{n} lines added, {d} removed",
      st_added: "New", st_deleted: "Removed", st_renamed: "Renamed", st_changed: "Changed", changesIn: "Changes in {path}",
      lookingPreview: "Looking for a preview…", noPreview: "No preview yet", noPreviewSub: "When the project has a page to show, it appears here.", pvWidth: "Preview width", phone: "Phone", laptop: "Laptop",
      reloadPv: "Reload the preview", pvTitle: "Preview of the project", chat: "Chat", backTo: "Back to {name}", settingsSoon: "Project settings will show here.",
      allProjects: "All projects", projects: "Projects",
    },
    es: {
      stLabel: "Pasos", stDesign: "Diseñar", stBuild: "Crear", stReview: "Revisar", stDeploy: "Publicar", stDone: "Listo", stNow: "Ahora", stNext: "Después", stYou: "Tú",
      wrongTry: "No funcionó. Inténtalo de nuevo.", aBot: "Un Bot", justNow: "Justo ahora", agoMin: "hace {n} min", agoH: "hace {n} h", agoD: "hace {n} días",
      loading: "Cargando…", couldNotLoad: "No se pudo cargar esto", tryAgain: "Intentar de nuevo", notAvail: "Aún no está disponible", partNA: "{title} se mostrará aquí.", partFail: "No se pudo cargar esta parte.", pageFail: "No se pudo cargar esta página.",
      newProject: "Proyecto nuevo", leadLine: "Crea software con un equipo de Bots. Tú decides qué sale.", openingProjects: "Abriendo tus proyectos…",
      noProjects: "Aún no hay proyectos", noProjectsSub: "Empieza uno desde un proyecto de GitHub, o empieza desde cero.", notOnGh: "Aún no está en GitHub", teamReady: "Equipo listo", setupTeamShort: "Configura el equipo", nToDecide: "{n} por decidir",
      backProjects: "Volver a los proyectos", name: "Nombre", namePh: "Portal de clientes", startFrom: "Empezar desde", createProject: "Crear proyecto", cancel: "Cancelar",
      lookingGh: "Buscando tus proyectos de GitHub…", startEmpty: "Empezar desde cero", startEmptySub: "Aún no hay código. El equipo empieza desde cero.",
      ghNA: "Tus proyectos de GitHub no están disponibles por ahora. Aún puedes empezar desde cero.", ghNone: "Aún no hay proyectos de GitHub. Conecta GitHub en Apps para empezar desde uno.", needName: "Ponle un nombre al proyecto.",
      team: "Equipo", teamChat: "Chat del equipo", artifacts: "Artefactos", show: "Mostrar", msgPh: "Escribe al equipo, o @ a un Bot", maxTitle: "Modo Max: más ayudantes y un tope de costo", msgAria: "Escribir al equipo", send: "Enviar", copyCode: "Copiar el código", seeChange: "Ver qué cambió en este archivo",
      setUpTeam: "Configura tu equipo", thing1: "1 cosa por decidir", thingN: "{n} cosas por decidir", nothingWaiting: "Nada espera tu decisión", project: "Proyecto", projAria: "Proyecto: {name}. Cambiar de proyecto",
      settings: "Configuración", backSet: "Volver a la configuración", deploy: "Publicar", needsYou: "Te necesita", working: "Trabajando", ready: "Listo", resizeTeam: "Cambiar el ancho del equipo", hideTeam: "Ocultar el equipo", hideArt: "Ocultar el panel del proyecto", openTeam: "Abrir el equipo", foldTeam: "Plegar el equipo a caras", openArt: "Abrir el panel del proyecto", foldArt: "Plegar el panel del proyecto al borde",
      nobodyYet: "nadie aún", nobodyYetCap: "Nadie aún", openTeamAria: "{label}: {names}. Abrir el equipo", openingTeam: "Abriendo el equipo…",
      hereTeam: "Este es tu equipo", fixRed: "Primero corrige la línea roja. Luego toca Se ve bien.", fillJobs: "Algunos puestos aún no tienen a nadie. Asígnalos y luego toca Se ve bien.",
      matched: "{lead} asignó tus Bots a los puestos. Revísalos y luego toca Se ve bien.", theLead: "El Líder", looksGood: "Se ve bien", choose: "Elegir", chooseFor: "Elegir para {label}",
      dragTitle: "Arrastra a un puesto", yourBots: "Tus Bots. Arrastra uno a un puesto, o toca Elegir.", noBots: "Aún no hay Bots", noBotsSub: "Agrega un Bot y luego dale un puesto.", autofill: "Autocompletar",
      roleErr: "Este Bot no puede tener ese puesto.", talkTo: "Hablar con el equipo", fullReview: "Abrir la revisión completa", viewApproved: "Aprobado. El Bot lo sabrá en unos segundos.", viewSent: "Enviado. El Bot publicará una versión nueva.", backList: "Volver a la lista", viewTaken: "Deshecho. No se envió nada.", viewLate: "Ya es tarde para deshacerlo.", waitOne: "{by} necesita tu visto bueno", waitMany: "{n} cosas necesitan tu visto bueno", waitOpen: "Abrir", addSecond: "Agrega un segundo Bot", addSecondSub: "El chat del equipo necesita dos Bots o más. Agrega uno y el chat se abre aquí.", newBot: "Bot nuevo",
      openingChat: "Abriendo el chat del equipo…", noMsgs: "Aún no hay mensajes", noMsgsSub: "Di qué quieres construir. El Líder responde primero.", addSecondPh: "Agrega un segundo Bot para escribir aquí",
      role_lead: "Líder", role_designer: "Diseñador", role_builder: "Constructor", role_reviewer: "Revisor", role_tester: "Probador", role_red_team: "Equipo rojo",
      rd_lead: "Planea el trabajo y mantiene al equipo en rumbo", rd_designer: "Dibuja cómo se ve", rd_builder: "Escribe el código", rd_reviewer: "Revisa el código en busca de errores antes de que lo veas", rd_tester: "Lo usa como un visitante y muestra pruebas", rd_red_team: "Intenta romperlo: casos raros, seguridad, privacidad",
      tab_files: "Artefactos", tabName_files: "Lo que los Bots hicieron para este proyecto", tab_decide: "Decidir", tab_changes: "Cambios", tab_preview: "Vista previa", tab_env: "Preparar", tab_deploy: "Publicar", tab_hood: "Por dentro", tabName_decide: "Por decidir", tabName_env: "¿Listo para crear?", artAria: "Artefactos", paneTitle: "Proyecto",
      lookingFiles: "Buscando lo que hicieron los Bots…", noFiles: "Todavía no hay nada", noFilesSub: "Aquí aparecen los tableros, documentos, hojas e imágenes que los Bots hagan para este proyecto.",
      files1: "1 cosa que hicieron los Bots", filesN: "{n} cosas que hicieron los Bots", openThing: "Abrir {title}", attached: "Adjunto al proyecto",
      k_board: "Tablero", k_doc: "Documento", k_sheet: "Hoja", k_pic: "Imagen", k_slides: "Diapositivas", k_page: "Página web", k_dash: "Panel", k_wb: "Pizarra", k_file: "Archivo",
      s_review: "Te espera", s_approved: "Aprobado", s_changes: "Cambios pedidos", s_rejected: "Rechazado",
      partNeeds: "Necesita esto", partHostPlans: "Configurar con Bots",
      turnOnDetails: "Activa Mostrar detalles y luego abre Por dentro, después Historial y Propuestas.",
      lookingDecide: "Buscando cosas por decidir…", nothingDecide: "Nada por decidir", nothingDecideSub: "Cuando el equipo tenga algo para ti, aparecerá aquí.", decided: "Decididas",
      done_approved: "Aprobado", done_changes: "Cambios solicitados", done_rejected: "Rechazado", sentTeam: "Enviado al equipo",
      kind_run: "Ejecutar un comando", runWill: "Las claves se ocultan en lo que imprime. Permite solo comandos en los que confíes.", runOnlyOnce: "Este usa una clave de tu código o de tu host, así que solo se puede permitir esta vez.", fCmd: "Comando", fKeys: "Claves que puede usar", fNoKeys: "Ninguna", fAskedBy: "Lo pidió", fSays: "{by} dice", runOnce: "Solo esta vez", runToday: "Hoy", runAlways: "Siempre en este proyecto", runHint: "Hoy dura hasta la medianoche. Siempre se puede quitar en Configuración, en Claves y apps.", readingRun: "Leyendo la tarjeta…", changeRecord: "Aprobar solo registra tu visto bueno. No publica ni sube nada.", kind_change: "Cambio", kind_design: "Diseño", kind_plan: "Plan", kind_deploy: "Publicación", kind_merge: "Fusión", kind_revert: "Deshacer", kind_rollback: "Volver atrás", kindRequest: "Solicitud",
      method_squash: "como un solo paso", method_merge: "conservando cada paso", method_rebase: "repitiendo cada paso encima",
      mergeWill: "Fusiona la propuesta #{n} en la línea principal, {how}. Aun así se detiene si fallan las revisiones.", mergeTitle: "¿Fusionar la propuesta #{n}?", mergeYes: "Sí, fusionar #{n}",
      undoWill: "Deshace el cambio {sha} agregando un paso nuevo. No se borra nada y no se envía nada a GitHub.", undoTitle: "¿Deshacer el cambio {sha}?", undoYes: "Sí, deshacer {sha}",
      rbNamed: "versión de {target} de {when}", rbPlain: "versión anterior de {when}", rbNone: "versión anterior", anEarlierTime: "una fecha anterior",
      rbWill: "Vuelve a la {nm}. Esto crea una rama nueva en GitHub con los archivos de esa versión. La línea principal no se toca.", rbWillMain: "Vuelve a la {nm}. Esto pone los archivos de esa versión en la línea principal de GitHub, encima de todo lo que hay ahora. No se borra nada. Si tu sitio está vinculado a GitHub, sale en vivo.", rbTitle: "¿Volver a una versión anterior?", rbYes: "Sí, volver",
      depWillGh: "Envía tu trabajo a una rama nueva en GitHub. Tú la fusionas.", depWillMain: "Pon tu trabajo en la línea principal de GitHub. Si tu sitio está vinculado a GitHub, sale en vivo.", depWill: "Envía tu trabajo a {to}.", depTitle: "¿Publicar en {to}?", depYes: "Sí, publicar en {to}",
      unknownWill: "{by} pidió algo que esta pantalla no sabe hacer, así que no se puede aprobar aquí. Pide cambios o recházalo.",
      chk_passing: "Pasan", chk_failing: "Fallan", chk_running: "Siguen en curso", chk_none: "Ninguna aún", chk_unknown: "No se pudo leer",
      readingFrom: "Leyéndolo desde {src}…", srcProject: "el proyecto", couldntRead: "No se pudo leer. Revisa antes de aprobar.",
      fTitle: "Título en GitHub", noTitle: "(sin título)", fFromTo: "De y hacia", fromInto: "{a} hacia {b}", fFiles: "Archivos", file1: "1 archivo", fileN: "{n} archivos", fVersion: "Versión", fChecks: "Revisiones", fState: "Estado", merged: "Ya fusionado", closed: "Cerrado", fChange: "El cambio", fEarlier: "Versión anterior", earlierW: "anterior",
      changesAsk: "¿Qué debe cambiar? (obligatorio)", whyOpt: "¿Por qué? (opcional)", changesPh: "Dile al equipo qué cambiar", reasonPh: "Una razón breve", sendChanges: "Enviar cambios", reject: "Rechazar",
      ifApprove: "Si apruebas", proposedBy: "Propuesto por {by}", openPreview: "Abrir la vista previa", seeChanges: "Ver los cambios",
      confirmNote: "No pasa nada hasta que toques el botón. Cancelar lo deja como está.", workingDots: "Trabajando…", approve: "Aprobar", askChanges: "Pedir cambios", writeChange: "Primero escribe qué debe cambiar.",
      fromLine: "Desde la línea {n}", added: "Agregado", removed: "Quitado", unchanged: "Sin cambios", noLines: "No hay líneas para mostrar.",
      comparing: "Comparando los archivos…", noChanges: "Aún no hay cambios", noChangesSub: "Cuando el Constructor cambie archivos, aparecerán aquí.", noRepo: "Este proyecto no tiene repositorio, así que aún no hay nada que comparar.",
      filesChanged1: "1 archivo cambiado", filesChangedN: "{n} archivos cambiados", lnAdd1: "1 línea agregada, {d} quitadas", lnAddN: "{n} líneas agregadas, {d} quitadas",
      st_added: "Nuevo", st_deleted: "Quitado", st_renamed: "Renombrado", st_changed: "Cambiado", changesIn: "Cambios en {path}",
      lookingPreview: "Buscando una vista previa…", noPreview: "Aún no hay vista previa", noPreviewSub: "Cuando el proyecto tenga una página para mostrar, aparecerá aquí.", pvWidth: "Ancho de la vista previa", phone: "Teléfono", laptop: "Computadora",
      reloadPv: "Recargar la vista previa", pvTitle: "Vista previa del proyecto", chat: "Chat", backTo: "Volver a {name}", settingsSoon: "Los ajustes del proyecto se mostrarán aquí.",
      allProjects: "Todos los proyectos", projects: "Proyectos",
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
  const w = (pre, k) => (k != null && T.en[pre + k] !== undefined ? t(pre + k) : undefined);
  const plural = (n, one, many) => (n === 1 ? t(one) : t(many, { n }));
  const wide = matchMedia("(min-width: 761px)");
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch { /* private window */ } },
  };
  const ic = (d, n = "") => `<svg class="i ${n}" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I = {
    code: ic(MB.CODE_ICON_PATHS || '<rect x="3.5" y="4" width="17" height="16" rx="3.5"/><path d="m9.2 10-2 2 2 2"/><path d="m14.8 10 2 2-2 2"/><path d="m12.9 9-1.8 6"/>'),
    wave: ic('<circle cx="12" cy="12" r="9.5"/><path d="M7 10.5v3M9.5 8.5v7M12 6.5v11M14.5 8.5v7M17 10.5v3"/>'),
    plus: ic('<path d="M12 5v14M5 12h14"/>'),
    back: ic('<path d="M15 6l-6 6 6 6"/>'),
    down: ic('<path d="M6 9l6 6 6-6"/>'),
    chev: ic('<path d="M9 6l6 6-6 6"/>'),
    left: ic('<path d="M15 6l-6 6 6 6"/>'),
    panel: (side) => ic(`<rect x="3" y="3" width="18" height="18" rx="2.5"/><path d="M${side === "left" ? 9 : 15} 3v18"/>`),
    gear: ic('<circle cx="12" cy="12" r="3"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M5.6 18.4l1.8-1.8M16.6 7.4l1.8-1.8"/>'),
    rocket: ic('<path d="M5 15c-1.5 1.2-2 4-2 4s2.8-.5 4-2M12 15l-3-3c1-3.5 4.5-7.5 10-8 0 5.5-4.5 9-8 10zM9 12H5l2-3h3M12 15v4l3-2v-3"/>'),
    phone: ic('<rect x="7" y="3" width="10" height="18" rx="2"/><path d="M11 18h2"/>'),
    laptop: ic('<rect x="4" y="5" width="16" height="11" rx="1.5"/><path d="M2.5 19h19"/>'),
    mic: ic('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>'),
    refresh: ic('<path d="M20 12a8 8 0 1 1-2.34-5.66M20 4v5h-5"/>'),
    bolt: ic('<path d="M13 3L5 13h6l-1 8 8-10h-6z"/>'),
    grip: '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="9" cy="6" r="1.2"/><circle cx="15" cy="6" r="1.2"/><circle cx="9" cy="12" r="1.2"/><circle cx="15" cy="12" r="1.2"/><circle cx="9" cy="18" r="1.2"/><circle cx="15" cy="18" r="1.2"/></svg>',
    ext: ic('<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>'),
  };

  // The six roles, in this order. Their names and the short line under each (a tooltip and the Choose menu's title) come from t().
  const ROLES = [{ role: "lead" }, { role: "designer" }, { role: "builder" }, { role: "reviewer" }, { role: "tester" }, { role: "red_team" }];
  const rl = (r) => t(`role_${r}`), rd = (r) => t(`rd_${r}`);
  // Rob (Nov 23): what the Bots made for this project comes first ("Artifacts"). Short words, so the six tabs sit on one row at every text size ("To decide" and "Environment" are the longer names the page itself uses).
  const TABS = () => ["files", "decide", "changes", "preview", "env", "deploy"].map((id) => [id, t(`tab_${id}`)]);
  const tabName = (id) => w("tabName_", id);
  // "Show details" (code-hood.js) adds one more tab, "Under the hood", that holds its own row of pills.
  const hoodOn = () => !!(MB.codeHood && MB.codeHood.on && MB.codeHood.panel && MB.codeHood.on(S.proj || { id: S.id }));
  const allTabs = () => (hoodOn() ? [...TABS(), ["hood", t("tab_hood")]] : TABS());
  const TARGET_NAME = { github: "GitHub", vercel: "Vercel", railway: "Railway", render: "Render" };
  const FALLBACK_COLOR = "#7a7f8a";

  const S = {
    screen: "list",            // "list" | "new" | "project" | "settings"
    projects: null, listErr: "", repos: null, reposErr: "",
    id: null, proj: null, projErr: "",
    roles: null, rolesErr: "", rule: "", ruleBusy: false,
    group: null, groupErr: "", sending: false,
    decisions: null, decErr: "", act: null, actErr: {}, busy: new Set(), cf: null, hist: null, facts: {},
    changes: null, chErr: "", open: new Set(), files: null, fErr: "",
    preview: null, pvErr: "", pvWidth: "laptop",
    tab: "decide", pane: "chat", teamShut: store.get("vb-vx-team") === "shut", artShut: store.get("vb-vx-art") === "shut",
    newName: "", newRepo: "", newTpl: "", newBusy: false, newErr: "",
    settingsSection: null,     // which Settings section to open first (from the Ready to build? checklist)
    groups: {},                // project id -> group id (voice talk finds the chat by it)
  };
  let host = null, poll = 0, seq = 0;
  const fail = (err, fb = t("wrongTry")) => (err && err.message && !/^HTTP \d+/.test(err.message) ? MB.plain ? MB.plain(err.message) : err.message : fb);
  const vc = (p) => `/api/vc/${p}`;
  const $ = (sel, root) => (root || host)?.querySelector(sel);
  const isHere = () => !!host && host.isConnected && MB.state.view === "code";
  const botOf = (id) => (MB.bot ? MB.bot(id) : null);
  const botName = (id) => botOf(id)?.name || t("aBot");
  const faceSize = () => (wide.matches ? 34 : 36);
  const face = (id, size) => {
    const b = botOf(id);
    return b && MB.avatarP ? MB.avatarP(b, size || faceSize(), { identity: true }) : `<span class="vx-noface" style="width:${size || faceSize()}px;height:${size || faceSize()}px"></span>`;
  };
  const roleLabel = (r) => (ROLES.some((x) => x.role === r) ? rl(r) : r);
  const part = (name) => (MB.codeParts && typeof MB.codeParts[name] === "function" ? MB.codeParts[name] : null);
  const idFromHash = () => { const m = location.hash.match(/^#view=code&id=([\w-]+)/); return m ? decodeURIComponent(m[1]) : null; };
  const setHash = (id) => { try { history.replaceState(null, "", location.pathname + location.search + (id ? `#view=code&id=${encodeURIComponent(id)}` : "#view=code")); } catch { /* fine */ } };
  const pending = () => (S.decisions || []).filter((d) => d.status === "pending");
  const leadId = () => ((S.roles?.roles || []).find((r) => r.role === "lead")?.bots || [])[0] || "";
  const projColor = () => (/^#[0-9a-f]{6}$/i.test(S.proj?.color || "") ? S.proj.color : FALLBACK_COLOR);
  const ago = (x) => {
    const ms = typeof x === "number" ? (x < 1e12 ? x * 1000 : x) : Date.parse(x);
    if (!ms) return "";
    const m = Math.floor((Date.now() - ms) / 60000);
    if (m < 1) return t("justNow");
    if (m < 60) return t("agoMin", { n: m });
    if (m < 1440) return t("agoH", { n: Math.floor(m / 60) });
    return t("agoD", { n: Math.floor(m / 1440) });
  };

  const stateBox = (title, text, btn) => `<div class="vx-state" role="status"><b>${esc(title)}</b>${text ? `<span class="mb-sub">${esc(text)}</span>` : ""}${btn || ""}</div>`;
  const loadingBox = (text = t("loading")) => `<div class="vx-state vx-loading" role="status" aria-live="polite"><span class="mb-sub">${esc(text)}</span></div>`;
  const errorBox = (text, retry) => `<div class="vx-state vx-error" role="alert"><b>${esc(t("couldNotLoad"))}</b><span class="mb-sub">${esc(text)}</span><button type="button" class="mb-btn sm" data-vc="${retry}">${esc(t("tryAgain"))}</button></div>`;

  // ---------------------------------------------------------------- data
  async function loadProjects() {
    try { S.projects = (await MB.api("GET", vc("projects"))).projects || []; S.listErr = ""; }
    catch (err) { S.projects = S.projects || []; S.listErr = fail(err); }
    paintList();
  }
  async function loadRepos() {
    try { S.repos = ((await MB.api("GET", "/api/code/projects")).projects || []).filter((p) => p.status !== "failed" && p.status !== "copying"); S.reposErr = ""; }
    catch (err) { S.repos = []; S.reposErr = fail(err); }
    paintNew();
  }
  async function loadRoles() {
    const id = S.id;
    try {
      const r = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}/roles`));
      if (id !== S.id) return;
      S.roles = r; S.rolesErr = "";
    } catch (err) { if (id !== S.id) return; S.rolesErr = fail(err); }
    paintTeam(); paintTop(); paintChatHead(); paintWaiting(); refreshSetup();
  }
  // The "Ready to build?" checklist reads the project when it is drawn, so it is drawn again when the team changes or the person comes back to it.
  function refreshSetup() { if (S.tab !== "env") return; const bd = $("#vx-abody"); if (bd) { bd.dataset.parts = ""; paintArtifacts(); } }
  async function loadProject() {
    const id = S.id;
    try {
      const p = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}`));
      if (id !== S.id) return;
      S.proj = p; S.projErr = ""; if (p.group_id) S.groups[id] = p.group_id;
      if (p.roles && !S.roles && Array.isArray(p.roles.roles)) S.roles = p.roles;
    } catch (err) { if (id !== S.id) return; S.projErr = fail(err); }
    paintTop(); paintChatHead(); paintTeam();
    loadGroup();
  }
  async function loadGroup() {
    const gid = S.proj?.group_id, id = S.id;
    if (!gid) { S.group = null; paintThread(); return; }
    const mine = ++seq;
    try {
      const g = await MB.api("GET", `/api/groups/${encodeURIComponent(gid)}`);
      if (id !== S.id || mine !== seq) return;
      S.group = g; S.groupErr = "";
    } catch (err) { if (id !== S.id) return; S.groupErr = fail(err); }
    paintThread();
  }
  async function loadDecisions(refresh = true, quiet = false) {
    const id = S.id, before = JSON.stringify(S.decisions), beforeStudio = MB.codeStudio?.renderHtml?.(id) || "";
    if (quiet) { if (live.has("decide")) return; live.add("decide"); }
    try {
      const [r] = await Promise.all([
        MB.api("GET", vc(`projects/${encodeURIComponent(id)}/decisions`)),
        MB.codeStudio?.load?.(id, quiet),
      ]);
      if (id !== S.id) return;
      S.decisions = r.decisions || r || []; S.decErr = "";
    }
    catch (err) { if (id !== S.id) return; if (quiet) return; S.decErr = fail(err); S.decisions = S.decisions || []; }
    finally { live.delete("decide"); }
    // A quiet refresh that finds nothing new draws nothing: the cursor, the keyboard and the note being typed stay as they are.
    if (quiet && JSON.stringify(S.decisions) === before && (MB.codeStudio?.renderHtml?.(id) || "") === beforeStudio) return;
    paintArtifacts(); paintTop(); paintSwitch();
    loadHist();
    // Facts are read when the list is opened or reloaded by the person, when a card is first seen, and on the Approve tap: never again on the 6 second poll.
    pending().forEach((d) => { if (d.action && FACT_KINDS.includes(d.action.type) && (refresh || !S.facts[d.id])) loadFacts(d.id); });
  }
  // What a waiting card would really do, read by the server from GitHub and git (never the Bot's own words).
  const FACT_KINDS = ["merge", "revert", "rollback", "run"];
  async function loadFacts(did, fresh) {
    const id = S.id, prev = S.facts[did];
    S.facts[did] = { ...(prev || {}), loading: true };
    try { const d = await MB.api("GET", `/api/vc/decisions/${encodeURIComponent(did)}/facts${fresh ? "?fresh=1" : ""}`); if (id !== S.id) return; S.facts[did] = { d }; }
    catch (err) { if (id !== S.id) return; S.facts[did] = { err: true }; }
    paintArtifacts();
  }
  // A "go back" card names an earlier deploy by its id. The deploy list gives it a plain name (what and when).
  async function loadHist() {
    const id = S.id;
    if (S.hist || !pending().some((d) => d.action && d.action.type === "rollback")) return;
    try { const r = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}/deploy`)); if (id !== S.id) return; S.hist = Object.fromEntries((r.history || []).map((h) => [h.id, h])); paintArtifacts(); }
    catch { /* the card then says "an earlier version" */ }
  }
  // The step line needs two facts whatever tab is open: are there changes, and has anything been deployed. Read when the page opens and every half minute.
  async function loadSteps() {
    const id = S.id;
    try { const r = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}/changes`)); if (id !== S.id) return; S.changes = r; } catch { if (id === S.id && !S.changes) S.changes = { files: [] }; }
    try { const r = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}/deploy`)); if (id !== S.id) return; S.deployed = (r.history || []).some((h) => h.status === "done"); S.way = r.way === "copy" ? "copy" : "main"; S.cardWay = r.card_way === "copy" ? "copy" : "main"; } catch { if (id === S.id && S.deployed == null) S.deployed = false; }
    paintSteps();
  }
  // A quiet load is the live refresh: it draws again only when what the server says has changed (so an open preview never reloads for nothing),
  // and a failed quiet load keeps what is on screen.
  const live = new Set(); // quiet loads in flight: one at a time per kind, so a slow answer never piles up behind the 6 second poll
  async function loadChanges(quiet) {
    const id = S.id, before = JSON.stringify(S.changes);
    if (quiet) { if (live.has("changes")) return; live.add("changes"); }
    try { const r = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}/changes`)); if (id !== S.id) return; S.changes = r; S.chErr = ""; }
    catch (err) { if (id !== S.id) return; if (quiet) return; S.chErr = fail(err); S.changes = S.changes || { files: [] }; }
    finally { live.delete("changes"); }
    if (quiet && S.tab !== "changes") return;
    if (!quiet || JSON.stringify(S.changes) !== before) paintArtifacts();
    if (JSON.stringify(S.changes) !== before) paintThread();   // file names in the chat turn into taps
  }
  async function loadPreview(quiet) {
    const id = S.id, before = JSON.stringify(S.preview);
    if (quiet) { if (live.has("preview")) return; live.add("preview"); }
    try { const r = await MB.api("GET", vc(`projects/${encodeURIComponent(id)}/preview`)); if (id !== S.id) return; S.preview = r; S.pvErr = ""; }
    catch (err) { if (id !== S.id) return; if (quiet) return; S.pvErr = fail(err); S.preview = S.preview || { url: null, kind: "none" }; }
    finally { live.delete("preview"); }
    if (quiet && S.tab !== "preview") return;
    if (!quiet || JSON.stringify(S.preview) !== before) paintArtifacts();
  }
  // The open Artifacts tab keeps up with the project by itself: no need to leave and come back.
  function refreshLive() {
    if (!isHere() || S.screen !== "project" || document.hidden) return;
    if (S.tab === "files" && S.files) loadFiles(true);
    else if (S.tab === "decide") loadDecisions(false, true);
    else if (S.tab === "changes" && S.changes) loadChanges(true);
    else if (S.tab === "preview" && S.preview) loadPreview(true);
  }
  // What the Bots made for this project: what they published for it (GET /api/artifacts?project=<id>), plus the Boards the person
  // attached when the project started (GET /api/vc/projects/<id>/board). Both are read-only here; opening one goes to the app's own viewer.
  async function loadFiles(quiet) {
    const id = S.id, before = JSON.stringify(S.files);
    if (quiet) { if (live.has("files")) return; live.add("files"); }
    try {
      const [list, bd] = await Promise.all([
        MB.api("GET", `/api/artifacts?project=${encodeURIComponent(id)}`),
        MB.api("GET", vc(`projects/${encodeURIComponent(id)}/board`)).catch(() => null),
      ]);
      if (id !== S.id) return;
      const rows = Array.isArray(list) ? list.slice() : [];
      const have = new Set(rows.map((a) => a.id));
      const extra = ((bd && bd.boards) || []).filter((b) => b.available && b.artifact && !have.has(b.artifact));
      const got = await Promise.all(extra.map((b) => MB.api("GET", `/api/artifacts/${b.artifact}`).catch(() => null)));
      if (id !== S.id) return;
      got.forEach((a) => { if (a && a.id && !have.has(a.id)) { a.attached = true; rows.push(a); have.add(a.id); } });
      rows.sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0));
      S.files = rows; S.fErr = "";
    } catch (err) { if (id !== S.id) return; if (quiet) return; S.fErr = fail(err); S.files = S.files || []; }
    finally { live.delete("files"); }
    if (quiet && S.tab !== "files") return;
    if (!quiet || JSON.stringify(S.files) !== before) paintArtifacts();
  }
  function loadTab() {
    if (S.tab === "files") loadFiles();
    else if (S.tab === "decide") loadDecisions();
    else if (S.tab === "changes") loadChanges();
    else if (S.tab === "preview") loadPreview();
    else paintArtifacts();
  }

  // ---------------------------------------------------------------- the page
  function open(id) {
    S.id = id; S.screen = "project"; S.proj = (S.projects || []).find((p) => p.id === id) || null;
    S.roles = null; S.rolesErr = ""; S.rule = ""; S.group = null; S.decisions = null; S.changes = null; S.preview = null; S.files = null; S.fErr = ""; S.deployed = null; S.way = null; S.cardWay = null; S.tick = 0;
    S.act = null; S.cf = null; S.hist = null; S.facts = {}; S.actErr = {}; S.open = new Set(); S.tab = "decide"; S.pane = "chat"; S.projErr = ""; S.decErr = "";
    if (S.back && S.back.id === id) { S.tab = S.back.tab || S.tab; S.pane = S.back.pane || S.pane; } S.view = null; S.back = null; // coming back from an artifact: the same project, the same tab
    if (S.proj?.group_id) S.groups[id] = S.proj.group_id;
    setHash(id);
    draw();
    loadProject(); loadRoles(); loadDecisions(); loadSteps(); loadChanges(true);
    if (S.tab === "files") loadFiles(); // coming back from an artifact lands on this tab: its list must load
    startPoll();
  }
  function toList() {
    S.screen = "list"; S.id = null; clearInterval(poll);
    setHash(null); draw(); loadProjects();
  }
  function startPoll() {
    clearInterval(poll);
    poll = setInterval(() => {
      if (!isHere() || S.screen !== "project" || document.hidden) return;
      loadGroup();
      refreshLive();
      if (++S.tick % 5 === 0) loadSteps();
    }, 6000);
  }

  function draw() {
    if (!host) return;
    if (S.screen === "list") return void drawList();
    if (S.screen === "new") return void drawNew();
    if (S.screen === "settings") return void drawSettings();
    drawProject();
  }

  // ---- project list ----
  function drawList() {
    host.innerHTML = `<div class="vx vx-page"><div class="vx-pagein"><header class="vx-ph"><h1 class="vx-h1 vx-only-wide">VectoCode</h1><button type="button" class="mb-btn primary" data-vc="new">${I.plus}${esc(t("newProject"))}</button></header>
      <p class="mb-sub vx-lead">${esc(t("leadLine"))}</p><div id="vx-plist"></div></div></div>`;
    paintList();
    if (S.projects == null) loadProjects();
  }
  function paintList() {
    const el = $("#vx-plist");
    if (!el || S.screen !== "list") return;
    if (S.projects == null) { el.innerHTML = loadingBox(t("openingProjects")); return; }
    if (S.listErr && !S.projects.length) { el.innerHTML = errorBox(S.listErr, "reload"); return; }
    if (!S.projects.length) { el.innerHTML = stateBox(t("noProjects"), t("noProjectsSub"), `<button type="button" class="mb-btn primary" data-vc="new">${I.plus}${esc(t("newProject"))}</button>`); return; }
    el.innerHTML = `<div class="vx-card vx-rows" role="list">${S.projects.map((p) => {
      const c = /^#[0-9a-f]{6}$/i.test(p.color || "") ? p.color : FALLBACK_COLOR;
      const sub = [p.repo || t("notOnGh"), p.roles_confirmed ? t("teamReady") : t("setupTeamShort")].join(" · ");
      return `<button type="button" class="vx-row vx-prow" role="listitem" data-vc="open" data-id="${esc(p.id)}"><span class="vx-dot" style="--pc:${esc(c)}"></span>
        <span class="vx-rmain"><b class="vx-rt">${MB.u(p.name)}</b><span class="mb-sub vx-rs">${esc(sub)}</span></span>
        ${p.pending ? `<span class="vx-count" aria-label="${esc(t("nToDecide", { n: p.pending }))}">${esc(t("nToDecide", { n: p.pending }))}</span>` : ""}<span class="vx-chev">${I.chev}</span></button>`;
    }).join("")}</div>${S.listErr ? `<div class="vx-err" role="alert">${esc(S.listErr)}</div>` : ""}`;
  }

  // ---- new project ----
  function drawNew() {
    host.innerHTML = `<div class="vx vx-page"><div class="vx-pagein"><header class="vx-ph"><button type="button" class="icon-btn vx-iback" data-vc="list" aria-label="${esc(t("backProjects"))}" title="${esc(t("backProjects"))}">${I.back}</button><h1 class="vx-h1">${esc(t("newProject"))}</h1></header>
      <form class="vx-newform" id="vx-newform" novalidate>
        <label class="vx-label" for="vx-newname">${esc(t("name"))}</label>
        <input id="vx-newname" class="mb-input vx-input" maxlength="60" autocomplete="off" placeholder="${esc(t("namePh"))}" value="${esc(S.newName)}" />
        <div class="vx-label" id="vx-replabel">${esc(t("startFrom"))}</div>
        <div id="vx-repos"></div>
        <div id="vx-tpls"></div>
        <div id="vx-newerr"></div>
        <div class="vx-btns"><button type="submit" class="mb-btn primary" id="vx-create">${esc(t("createProject"))}</button><button type="button" class="mb-btn" data-vc="list">${esc(t("cancel"))}</button></div>
      </form></div></div>`;
    paintNew();
    if (S.repos == null) loadRepos();
    $("#vx-newname")?.focus({ preventScroll: true });
  }
  function paintNew() {
    const el = $("#vx-repos");
    if (!el || S.screen !== "new") return;
    MB.codeTemplates?.paintNew($("#vx-tpls"), S, paintNew);
    if (S.repos == null) { el.innerHTML = loadingBox(t("lookingGh")); return; }
    const opts = [{ v: "", t: t("startEmpty"), s: t("startEmptySub") }, ...S.repos.map((r) => ({ v: r.repo, t: r.repo.split("/").pop(), s: r.repo }))];
    el.innerHTML = `<div class="vx-card vx-rows" role="radiogroup" aria-labelledby="vx-replabel">${opts.map((o) => `<button type="button" class="vx-row vx-opt" role="radio" aria-checked="${S.newRepo === o.v && !S.newTpl}" data-vc="repo" data-repo="${esc(o.v)}"><span class="vx-radio" aria-hidden="true"></span><span class="vx-rmain"><b class="vx-rt">${esc(o.t)}</b><span class="mb-sub vx-rs">${esc(o.s)}</span></span></button>`).join("")}</div>
      ${S.reposErr ? `<div class="mb-sub vx-fine">${esc(t("ghNA"))}</div>` : !S.repos.length ? `<div class="mb-sub vx-fine">${esc(t("ghNone"))}</div>` : ""}`;
    const err = $("#vx-newerr"); if (err) err.innerHTML = S.newErr ? `<div class="vx-err" role="alert">${esc(S.newErr)}</div>` : "";
    const b = $("#vx-create"); if (b) b.disabled = S.newBusy;
  }
  async function createProject() {
    const name = ($("#vx-newname")?.value || "").trim();
    S.newName = name;
    if (!name && !S.newTpl) { S.newErr = t("needName"); paintNew(); $("#vx-newname")?.focus(); return; }
    if (S.newBusy) return;
    S.newBusy = true; S.newErr = ""; paintNew();
    try {
      const body = { name }; if (S.newRepo) body.repo = S.newRepo;
      // A template makes the project and writes its starter files into the working copy, as a change to decide on.
      const p = S.newTpl && MB.codeTemplates ? (await MB.codeTemplates.start(S.newTpl, name)).project : await MB.api("POST", vc("projects"), body);
      S.newBusy = false; S.newName = ""; S.newRepo = ""; S.newTpl = "";
      S.projects = null;
      open(p.id);
    } catch (err) { S.newBusy = false; S.newErr = fail(err); paintNew(); }
  }

  // Folds or opens the Artifacts pane (laptop); anything that sends the person to a tab in it opens it first.
  function artOpen(open) {
    S.artShut = !open; store.set("vb-vx-art", S.artShut ? "shut" : "open");
    host.querySelector(".vx")?.setAttribute("data-art", S.artShut ? "shut" : "open");
    const b = host.querySelector(".vx-afold");
    if (b) { const l = S.artShut ? t("openArt") : t("foldArt"); b.innerHTML = S.artShut ? I.left : I.chev; b.setAttribute("aria-expanded", String(!S.artShut)); b.setAttribute("aria-label", l); b.title = l; }
    paintChatHead();
    MB.paneReclamp?.();
  }

  // ---- one project ----
  function drawProject() {
    host.innerHTML = `<div class="vx" data-pane="${S.pane}" data-team="${S.teamShut ? "shut" : "open"}" data-art="${S.artShut ? "shut" : "open"}">
      <header class="vx-top" id="vx-top"></header>
      <ol class="vx-steps" id="vx-steps" aria-label="${esc(t("stLabel"))}" hidden></ol>
      <div class="vx-panes">
        <button type="button" class="vx-strip vx-tstrip" data-vc="fold" aria-label="${esc(t("openTeam"))}" title="${esc(t("openTeam"))}">${I.panel("left")}<span>${esc(t("team"))}</span></button>
        <aside class="vx-team" id="vx-team" aria-label="${esc(t("team"))}"></aside>
        <div class="vx-tgrip" id="vx-tgrip" role="separator" aria-orientation="vertical" aria-label="${esc(t("resizeTeam"))}" tabindex="0"></div>
        <section class="vx-chat" id="vx-chat" aria-label="${esc(t("teamChat"))}">
          <div class="vx-chead" id="vx-chead"></div>
          <div class="vx-wait-host" id="vx-wait"></div>
          <div class="vx-scroll" id="vx-scroll"><div class="vx-thread" id="vx-thread"></div></div>
          <div class="composer-wrap vx-compose fade-above">
            <div id="vx-sendnote"></div>
            ${MB.attach?.composer ? MB.attach.composer({ kind: "groups", id: S.proj?.group_id || S.id, paste: true, cls: "", form: 'id="vx-form"', textId: "vx-text", textAttrs: 'data-fk="text"', placeholder: t("msgPh"), max: 2000, micId: "vx-mic", sendId: "vx-send", foot: `<button type="button" class="vx-maxbtn" data-vc="max" title="${esc(t("maxTitle"))}">${I.bolt}Max</button>` })
              : `<form class="composer" id="vx-form" novalidate><textarea id="vx-text" rows="1" maxlength="2000" placeholder="${esc(t("msgPh"))}" aria-label="${esc(t("msgAria"))}"></textarea><div class="composer-foot"><button type="button" class="vx-maxbtn" data-vc="max">${I.bolt}Max</button><span class="spacer"></span><button type="submit" class="send" id="vx-send" aria-label="${esc(t("send"))}">${I.back}</button></div></form>`}
          </div>
        </section>
        <aside class="vx-artifacts" id="vx-art" aria-label="${esc(t("artifacts"))}">
          <div class="vx-ahead"><h2 class="vx-h2"><button type="button" class="vx-atitle" data-vc="afold" tabindex="-1">${esc(t("paneTitle"))}<span class="vx-n" id="vx-acount" hidden></span></button></h2><button type="button" class="icon-btn vx-afold" data-vc="afold" aria-expanded="${!S.artShut}" aria-label="${esc(S.artShut ? t("openArt") : t("foldArt"))}" title="${esc(S.artShut ? t("openArt") : t("foldArt"))}">${S.artShut ? I.left : I.chev}</button></div>
          <div class="vx-tabwrap"><div class="vx-tabs" id="vx-tabs" role="tablist" aria-label="${esc(t("artAria"))}"></div></div>
          <div class="vx-abody" id="vx-abody"></div>
        </aside>
        <button type="button" class="vx-strip vx-astrip" data-vc="afold" aria-label="${esc(t("openArt"))}" title="${esc(t("openArt"))}">${I.panel("right")}<span>${esc(t("paneTitle"))}</span></button>
      </div>
      <nav class="vx-switch" id="vx-switch" aria-label="${esc(t("show"))}"></nav></div>`;
    try { MB.mic?.($("#vx-text"), { button: $("#vx-mic"), end: true, form: $("#vx-form") }); } catch { /* no voice here */ }
    const art = $("#vx-art");
    if (art && MB.paneGrip && wide.matches) MB.paneGrip(art, "code-artifacts", { label: t("artifacts"), reserve: () => ($("#vx-team")?.offsetWidth || 0) });
    teamGrip();
    paintTop(); paintSteps(); paintTeam(); paintChatHead(); paintWaiting(); paintThread(); paintArtifacts(); paintSwitch();
    voiceRegister();
  }

  function statusLine() {
    if (S.projErr) return "";
    const n = pending().length;
    if (S.roles && !S.roles.confirmed) return t("setUpTeam");
    if (n) return plural(n, "thing1", "thingN");
    return S.decisions ? t("nothingWaiting") : "";
  }
  // The step line above the panes: Design, Build, Review, Deploy, each with the face of the Bot on it. It only reads what the page already loaded.
  function paintSteps() {
    const el = $("#vx-steps");
    if (!el || S.screen !== "project") return;
    const roleBot = (role) => ((S.roles?.roles || []).find((r) => r.role === role)?.bots || [])[0] || "";
    // Nothing is drawn until the page knows its decisions, its changes and its deploys: a guess would flip when the person opens a tab.
    if (S.decisions == null || S.changes == null || S.deployed == null) { el.innerHTML = ""; el.hidden = true; return; }
    el.hidden = false;
    const decs = S.decisions, pend = pending();
    const changed = (S.changes.files || []).length > 0, deployed = S.deployed === true;
    const buildDone = changed || deployed;
    const designDone = decs.some((d) => d.status !== "pending") || buildDone;
    const reviewDone = deployed || (buildDone && decs.length > 0 && !pend.length);
    const done = [designDone, buildDone, reviewDone, deployed];
    const now = done.findIndex((x) => !x);
    const steps = [["stDesign", roleBot("designer")], ["stBuild", roleBot("builder")], ["stReview", ""], ["stDeploy", roleBot("lead")]];
    const word = (i) => (done[i] ? t("stDone") : i === now ? t("stNow") : t("stNext"));
    el.innerHTML = steps.map(([k, bot], i) => `<li class="vx-step ${done[i] ? "done" : i === now ? "now" : "next"}"${i === now ? ' aria-current="step"' : ""}><span class="vx-stdot">${done[i] ? "&#10003;" : i + 1}</span><span class="vx-stface">${k === "stReview" ? "" : bot ? face(bot, 22) : ""}</span><span class="vx-sttxt"><b>${esc(t(k))}</b><small>${esc(k === "stReview" && i === now ? t("stYou") : word(i))}</small></span></li>`).join("");
  }
  function paintTop() {
    const el = $("#vx-top");
    if (!el || S.screen !== "project") return;
    const name = S.proj?.name || t("project");
    el.innerHTML = `<button type="button" class="vx-pname" data-vc="projmenu" aria-haspopup="menu" aria-label="${esc(t("projAria", { name }))}"><span class="vx-dot" style="--pc:${esc(projColor())}"></span><b class="vx-pn">${esc(name)}</b>${I.down}</button>
      <span class="vx-status" role="status">${esc(statusLine())}</span><span class="spacer"></span><span class="vx-hood" id="vx-hood"></span>
      <button type="button" class="mb-btn vx-tbtn" data-vc="settings">${I.gear}<span>${esc(t("settings"))}</span></button>
      <button type="button" class="mb-btn vx-tbtn vx-deploybtn" data-vc="deploytab">${I.rocket}<span>${esc(t("deploy"))}</span></button>`;
    MB.codeHood?.switch?.($("#vx-hood"), S.proj || { id: S.id }, () => { if (!hoodOn() && S.tab === "hood") S.tab = "decide"; const bd = $("#vx-abody"); if (bd) bd.dataset.parts = ""; paintArtifacts(); loadTab(); });
  }

  // ---- team column ----
  function botStatus(id) {
    const b = botOf(id);
    if (!b) return "";
    const st = MB.botState ? MB.botState(b) : (b.working ? "working" : "idle");
    return st === "needs" ? t("needsYou") : st === "working" ? t("working") : t("ready");
  }
  function paintTeam() {
    const el = $("#vx-team");
    if (!el || S.screen !== "project") return;
    const shut = S.teamShut && wide.matches;
    host.querySelector(".vx")?.setAttribute("data-team", S.teamShut ? "shut" : "open");
    const R = S.roles;
    const fold = `<button type="button" class="icon-btn vx-fold" data-vc="fold" aria-expanded="${!S.teamShut}" aria-label="${esc(S.teamShut ? t("openTeam") : t("foldTeam"))}" title="${esc(S.teamShut ? t("openTeam") : t("foldTeam"))}">${S.teamShut ? I.chev : I.left}</button>`;
    if (!R && !S.rolesErr) { el.innerHTML = `<div class="vx-thead"><h2 class="vx-h2">${esc(t("team"))}</h2>${fold}</div>${loadingBox(t("openingTeam"))}`; return; }
    if (S.rolesErr && !R) { el.innerHTML = `<div class="vx-thead"><h2 class="vx-h2">${esc(t("team"))}</h2>${fold}</div>${errorBox(S.rolesErr, "reroles")}`; return; }
    const by = Object.fromEntries((R.roles || []).map((r) => [r.role, r]));
    if (shut) {
      el.innerHTML = `<div class="vx-thead">${fold}</div><div class="vx-faces-col">${ROLES.map((r) => { const ids = by[r.role]?.bots || []; return `<button type="button" class="vx-fcell" data-vc="fold" aria-label="${esc(t("openTeamAria", { label: rl(r.role), names: ids.map(botName).join(", ") || t("nobodyYet") }))}" title="${esc(rl(r.role))}">${ids[0] ? face(ids[0], 34) : '<span class="vx-noface"></span>'}</button>`; }).join("")}</div>`;
      return;
    }
    const empty = ROLES.filter((r) => !(by[r.role]?.bots || []).length).length;
    const probs = (R.problems || []).slice();
    const blocked = probs.length > 0 || empty > 0;
    const card = R.confirmed ? "" : `<div class="vx-card vx-look"><b class="vx-ct">${esc(t("hereTeam"))}</b><span class="mb-sub">${blocked ? esc(probs.length ? t("fixRed") : t("fillJobs")) : esc(t("matched", { lead: botName(leadId()) || t("theLead") }))}</span>
        <div class="vx-btns"><button type="button" class="mb-btn primary" data-vc="confirm" ${blocked || S.ruleBusy ? "disabled" : ""}>${esc(t("looksGood"))}</button></div></div>`;
    const rule = [S.rule, ...probs].filter(Boolean);
    const rows = ROLES.map((r) => {
      const ids = by[r.role]?.bots || [];
      const names = ids.map(botName).join(", ");
      const stat = ids.length ? [...new Set(ids.map(botStatus).filter(Boolean))].join(", ") : "";
      return `<div class="vx-role" data-role="${r.role}" title="${esc(rd(r.role))}">
        <span class="vx-rfaces">${ids.length ? face(ids[0]) + (ids.length > 1 ? `<i class="vx-plus">+${ids.length - 1}</i>` : "") : '<span class="vx-noface" aria-hidden="true"></span>'}</span>
        <span class="vx-rmain"><b class="vx-rt">${esc(rl(r.role))}</b><span class="mb-sub vx-rs">${esc(names || t("nobodyYetCap"))}${stat ? ` · <span class="vx-rstat ${stat === t("needsYou") ? "need" : ""}">${esc(stat)}</span>` : ""}</span></span>
        <button type="button" class="mb-btn sm vx-choose" data-vc="choose" data-role="${r.role}" aria-haspopup="menu" aria-label="${esc(t("chooseFor", { label: rl(r.role) }))}">${esc(t("choose"))}</button></div>`;
    }).join("");
    const tray = (R.bots || []).map((b) => `<span class="vx-chip" draggable="true" data-bot="${esc(b.id)}" title="${esc(t("dragTitle"))}">${face(b.id, 28)}<span class="vx-chipn">${esc(b.name)}</span></span>`).join("");
    el.innerHTML = `<div class="vx-thead"><h2 class="vx-h2">${esc(t("team"))}</h2><button type="button" class="mb-btn sm" data-vc="autofill" ${S.ruleBusy ? "disabled" : ""}>${I.bolt}${esc(t("autofill"))}</button>${fold}</div>
      <div class="vx-tbody">${card}${rule.map((x) => `<div class="vx-rule" role="alert">${esc(x)}</div>`).join("")}
        <div class="vx-card vx-rolelist">${rows}</div>
        ${(R.bots || []).length ? `<div class="vx-label vx-traylab">${esc(t("yourBots"))}</div><div class="vx-tray">${tray}</div>` : stateBox(t("noBots"), t("noBotsSub"))}</div>`;
  }

  // Assign: the one place that changes a role.
  async function setRole(role, botId, on) {
    S.rule = ""; S.ruleBusy = true;
    try {
      await MB.api("PUT", vc(`projects/${encodeURIComponent(S.id)}/roles/${role}`), { bot_id: botId, on });
    } catch (err) { S.rule = fail(err, t("roleErr")); }
    S.ruleBusy = false;
    await loadRoles();
    refreshList();
  }
  async function autofill() {
    S.rule = ""; S.ruleBusy = true; paintTeam();
    try { await MB.api("POST", vc(`projects/${encodeURIComponent(S.id)}/roles/autofill`)); }
    catch (err) { S.rule = fail(err); }
    S.ruleBusy = false; await loadRoles(); refreshList();
  }
  async function confirmTeam() {
    S.rule = ""; S.ruleBusy = true; paintTeam();
    try { await MB.api("POST", vc(`projects/${encodeURIComponent(S.id)}/roles/confirm`)); }
    catch (err) { S.rule = fail(err); }
    S.ruleBusy = false; await loadRoles(); refreshList();
  }
  const refreshList = () => { S.projects = null; };
  function chooseMenu(btn, role) {
    const R = S.roles; if (!R) return;
    const cur = (R.roles.find((r) => r.role === role)?.bots) || [];
    const meta = ROLES.find((r) => r.role === role);
    MB.menu(btn, (R.bots || []).map((b) => ({
      label: b.name, checked: cur.includes(b.id),
      onClick: () => {
        if (role === "lead") { if (!cur.includes(b.id)) setRole("lead", b.id, true); return; }
        setRole(role, b.id, !cur.includes(b.id));
      },
    })), { title: `${rl(meta.role)}: ${rd(meta.role)}`, label: t("chooseFor", { label: rl(meta.role) }) });
  }

  // The Team pane's width: drag the handle on its right edge (arrow keys too); the width is remembered.
  function teamGrip() {
    const g = $("#vx-tgrip"), vx = host.querySelector(".vx"), team = $("#vx-team");
    if (!g || !vx || !team) return;
    const MINW = 260, MAXW = 480;
    const put = (w, keep) => { w = Math.max(MINW, Math.min(MAXW, Math.round(w))); vx.style.setProperty("--tw", w + "px"); g.setAttribute("aria-valuenow", String(w)); if (keep) store.set("vb-vx-teamw", String(w)); return w; };
    const saved = Number(store.get("vb-vx-teamw")); if (saved >= MINW) put(saved);
    g.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return; e.preventDefault();
      const x0 = e.clientX, w0 = team.getBoundingClientRect().width; g.setPointerCapture(e.pointerId); g.classList.add("drag"); document.body.classList.add("pane-drag");
      const move = (ev) => put(w0 + (ev.clientX - x0));
      const up = () => { g.removeEventListener("pointermove", move); g.removeEventListener("pointerup", up); g.removeEventListener("pointercancel", up); g.classList.remove("drag"); document.body.classList.remove("pane-drag"); put(team.getBoundingClientRect().width, true); };
      g.addEventListener("pointermove", move); g.addEventListener("pointerup", up); g.addEventListener("pointercancel", up);
    });
    g.addEventListener("keydown", (e) => {
      const step = e.shiftKey ? 48 : 16, w = team.getBoundingClientRect().width;
      if (e.key === "ArrowRight") { e.preventDefault(); put(w + step, true); } else if (e.key === "ArrowLeft") { e.preventDefault(); put(w - step, true); }
    });
    g.addEventListener("dblclick", () => { vx.style.removeProperty("--tw"); store.set("vb-vx-teamw", ""); });
  }

  // ---- chat ----
  // What waits on the owner from this project's Bots (approvals), shown right in the chat so nobody has to leave VectoCode to find them.
  const answered = new Set(); // approvals answered here: they stay hidden until the list catches up
  const waitItems = () => {
    const mine = new Set((S.roles?.roles || []).flatMap((r) => r.bots || []));
    const list = MB.waiting?.ordered ? MB.waiting.ordered() : (MB.waiting?.data?.() || {}).open || []; // the same order as Today
    return list.filter((i) => i.kind === "approval" && mine.has(i.botId) && !answered.has(String(i.id)));
  };
  function paintWaiting() {
    const el = $("#vx-wait");
    if (!el || S.screen !== "project") return;
    const w = waitItems();
    const teach = MB.waiting?.teachHtml?.() || "";
    if (!w.length) { el.innerHTML = teach; return; }
    const it = w[0], opts = it.answerable && !MB.waiting?.needsDetail?.(it) ? (it.options || []).slice(0, 2) : [];
    el.innerHTML = `<div class="vx-wait" role="group" aria-label="${esc(t("needsYou"))}"><div class="vx-wmain"><b>${esc(t(w.length > 1 ? "waitMany" : "waitOne", { n: w.length, by: it.bot || "" }))}</b><span class="mb-sub vx-wt">${esc((w.length > 1 && it.bot ? `${it.bot}: ` : "") + (it.title || ""))}</span></div><div class="vx-wbtns">${opts.length ? opts.map((o, k) => `<button type="button" class="mb-btn${k ? "" : " primary"}" data-vc="wans" data-k="${k}" data-wid="${esc(String(it.id))}">${MB.serverText(o) || esc(o)}</button>`).join("") : `<button type="button" class="mb-btn" data-vc="wopen" data-wid="${esc(String(it.id))}">${esc(t("waitOpen"))}</button>`}</div></div>${teach}`;
  }
  MB.on("waitingData", () => { if (isHere() && S.screen === "project") paintWaiting(); });
  function paintChatHead() {
    const el = $("#vx-chead");
    if (!el || S.screen !== "project") return;
    const lead = leadId(), can = !!(MB.voiceTalk && S.proj?.group_id && lead);
    el.innerHTML = `<h2 class="vx-h2">${esc(t("teamChat"))}</h2><span class="spacer"></span>${can ? `<button type="button" class="mb-btn sm vx-talk" data-vc="talk">${I.wave}${esc(t("talkTo", { name: botName(lead) }))}</button>` : ""}`;
  }
  // The same little row under each message as the normal chat and the group chat: Reply, Copy, Read aloud, React (features/quote.js, speech.js,
  // reactions.js do the work and find the row by its data-scope, data-id and data-author).
  const SVG = {
    copy: '<svg viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/></svg>',
    speak: '<svg viewBox="0 0 24 24"><path d="M11 5 6 9H3v6h3l5 4z"/><path class="wave1" d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path class="wave2" d="M18.5 7a7 7 0 0 1 0 10"/><rect class="stopsq" x="14.5" y="8.5" width="7" height="7" rx="1"/></svg>',
    react: '<svg viewBox="0 0 24 24"><circle cx="11" cy="12" r="8"/><path d="M8 14c.8 1.2 1.9 1.8 3 1.8s2.2-.6 3-1.8"/><path d="M9 9.5h.01M13 9.5h.01"/><path d="M19 3v4M17 5h4"/></svg>',
  };
  const scopeId = () => `groups:${S.proj?.group_id || ""}`;
  function actionsHtml(m, bot) {
    const R = MB.reactions, scope = scopeId();
    const chips = bot && R && m.reactions?.length ? R.scoped(m, "bot", scope) : "";
    const reply = bot && MB.quote ? MB.quote.replyButton() : "";
    return `<div class="actions vx-acts">${chips}${reply}<button type="button" title="Copy" aria-label="Copy" data-vc-copy="${m.id}">${SVG.copy}</button>${bot ? `<button type="button" title="Read aloud" aria-label="Read aloud" data-act="speak">${SVG.speak}</button>` : ""}<button type="button" title="React" aria-label="Add a reaction" data-act="react">${SVG.react}</button></div>`;
  }
  // A message as the coding chat shows it: code blocks (```) in their own box with a Copy button, and a file name that is one of the
  // project's changed files is a tap that opens that file's change in the Changes tab. Everything else is plain text as before.
  const changedPaths = () => (S.changes?.files || []).map((x) => x.path).filter(Boolean);
  function fileLinks(escaped) {
    const paths = changedPaths();
    if (!paths.length) return escaped;
    return escaped.replace(/(^|[\s(`"'])([\w@.\/-]+\.[A-Za-z0-9]{1,8})(?=$|[\s)`"',.:;!?])/g, (all, pre, tok) => {
      const hit = paths.find((p) => p === tok) || (paths.filter((p) => p.endsWith("/" + tok)).length === 1 ? paths.find((p) => p.endsWith("/" + tok)) : null);
      return hit ? `${pre}<button type="button" class="vx-flink" data-vc="chatfile" data-path="${esc(hit)}" title="${esc(t("seeChange"))}"><code>${tok}</code></button>` : all;
    });
  }
  function chatText(text) {
    // The line break right after a closing ``` ends the box's line: dropped, so no empty line shows under the box.
    const parts = String(text || "").split(/```[^\n]*\n([\s\S]*?)```/).map((p, i) => (i && i % 2 === 0 ? p.replace(/^\n/, "") : p));
    return parts.map((p, i) => i % 2
      ? `<div class="vx-codebox"><button type="button" class="icon-btn vx-copycode" data-vc="copycode" title="${esc(t("copyCode"))}" aria-label="${esc(t("copyCode"))}">${SVG.copy}</button><pre class="vx-pre"><code>${esc(p.replace(/\n$/, ""))}</code></pre></div>`
      : (p ? `<span translate="no">${fileLinks(esc(p)).replace(/\n/g, "<br>")}</span>` : "")).join("");
  }
  function msgHtml(m) {
    if (m.kind === "system" || m.kind === "pass") return `<div class="vx-sys">${MB.u(m.text)}</div>`;
    if (m.kind === "react") return "";
    const bot = m.authorId != null;
    const raw = String(m.text || "");
    const att = MB.attach?.render ? MB.attach.render(raw, S.group?.leadId) : { cards: "", text: raw };
    const sp = MB.quote && !bot ? MB.quote.split(att.text) : { quotes: [], rest: att.text };
    const body = (sp.quotes.length ? MB.quote.sentHtml(sp.quotes) : "") + att.cards + chatText(sp.rest);
    const scope = scopeId();
    if (!bot) {
      const chips = MB.reactions && m.reactions?.length ? MB.reactions.scoped(m, "user", scope) : "";
      return `<div class="vx-m mine" data-id="${m.id}" data-scope="${esc(scope)}"><div class="vx-mcol"><div class="vx-bubble">${body}</div>${chips}${actionsHtml(m, false)}</div></div>`;
    }
    const role = (S.roles?.roles || []).find((r) => (r.bots || []).includes(m.authorId));
    const who = m.authorName || botName(m.authorId);
    return `<div class="vx-m" data-id="${m.id}" data-scope="${esc(scope)}" data-author="${esc(String(m.authorId))}" data-who="${esc(who)}"><span class="vx-mface">${face(m.authorId, 32)}</span><div class="vx-mmain"><div class="vx-who"><b translate="no">${esc(who)}</b>${role ? `<span class="mb-sub">${esc(role.label)}</span>` : ""}</div><div class="vx-mtext">${body}</div>${actionsHtml(m, true)}</div></div>`;
  }
  // Copy under a message; Read aloud asks for the whole message text here (speech.js).
  const msgOf = (id) => (S.group?.messages || []).find((x) => String(x.id) === String(id));
  (MB.speechSources ||= []).push((row) => {
    if (!row.classList.contains("vx-m")) return undefined;
    const m = msgOf(row.dataset.id);
    if (!m) return undefined;
    const x = MB.attach?.render ? MB.attach.render(m.fullText || m.text, S.group?.leadId).text : String(m.fullText || m.text || "");
    return (m.authorId != null && MB.plainSrc ? MB.plainSrc(x, true) : x).replace(/\s+/g, " ").trim();
  });
  document.addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-vc-copy]");
    if (!b || !b.closest(".vx-m")) return;
    const m = msgOf(b.dataset.vcCopy);
    if (!m) return;
    Promise.resolve().then(() => navigator.clipboard.writeText(m.fullText || m.text)).then(() => {
      b.classList.add("copied"); b.title = b.ariaLabel = "Copied";
      setTimeout(() => { b.classList.remove("copied"); b.title = b.ariaLabel = "Copy"; }, 1000);
    }, () => MB.toast("Couldn't copy. Select the text and copy it by hand."));
  });
  function paintThread() {
    const el = $("#vx-thread"), sc = $("#vx-scroll");
    if (!el || S.screen !== "project") return;
    const ta = $("#vx-text"), send = $("#vx-send");
    const none = S.proj && !S.proj.group_id;
    let h;
    if (none) h = stateBox(t("addSecond"), t("addSecondSub"), `<button type="button" class="mb-btn" data-vc="newbot">${I.plus}${esc(t("newBot"))}</button>`);
    else if (S.projErr && !S.proj) h = errorBox(S.projErr, "reproj");
    else if (!S.proj || (!S.group && !S.groupErr)) h = loadingBox(t("openingChat"));
    else if (S.groupErr && !S.group) h = errorBox(S.groupErr, "regroup");
    else if (!(S.group.messages || []).length) h = stateBox(t("noMsgs"), t("noMsgsSub"));
    else h = (S.group.messages || []).map(msgHtml).join("");
    const key = h;
    if (el._h === key) { }
    else {
      const near = !sc || sc.scrollHeight - sc.scrollTop - sc.clientHeight < 80 || !el._h;
      el.innerHTML = h; el._h = key;
      if (sc && near) sc.scrollTop = sc.scrollHeight;
    }
    const off = !!none || !S.group;
    if (ta) { ta.disabled = off || S.sending; ta.placeholder = none ? t("addSecondPh") : t("msgPh"); }
    if (send) send.disabled = off || S.sending;
    MB.voiceTalk && MB.voiceTalk.register && voiceRegister(true);
  }
  async function sendMessage() {
    const ta = $("#vx-text"), gid = S.proj?.group_id;
    const text = (ta?.value || "").trim();
    const files = MB.attach?.ids ? MB.attach.ids("groups", gid) : [];
    if ((!text && !files.length) || S.sending || !gid) return;
    if (MB.attach?.busy && MB.attach.busy("groups", gid)) return;
    const spoken = !!window.__mbVoiceOut && window.__mbVoiceOut === text;
    // Quoted words (the Reply icon) go first as lines the Bot reads, like the group chat.
    const qs = scopeId();
    const qt = MB.quote ? MB.quote.peek(qs, text.length) : { prefix: "" };
    if (qt.ok === false) { MB.toast(MB.quote.tooLong, { kind: "error" }); return; }
    S.sending = true; paintThread();
    const note = $("#vx-sendnote");
    try {
      const body = { text: qt.prefix + text }; if (files.length) body.files = files;
      if (qt.count) { const to = qt.all ? [S.group?.leadId, ...(S.group?.members || [])].filter(Boolean) : qt.authors; if (to?.length) body.to = to; }
      // Words the owner spoke (the talk set them): answered by the quick voice reply, like a group chat call.
      if (spoken) body.voice = true;
      await MB.api("POST", `/api/groups/${encodeURIComponent(gid)}/messages`, body);
      ta.value = ""; ta.style.height = "auto";
      MB.quote?.take(qs);
      MB.attach?.clear?.("groups", gid);
      if (note) note.innerHTML = "";
    } catch (err) { if (note) note.innerHTML = `<div class="vx-err" role="alert">${esc(fail(err))}</div>`; }
    S.sending = false;
    await loadGroup();
    // Words the owner spoke never put the cursor back in the box: on a phone that opens the keyboard in the middle of a call.
    if (!spoken) $("#vx-text")?.focus({ preventScroll: true });
  }
  let voiceDone = false;
  function voiceRegister() {
    if (voiceDone && !(MB.voiceTalk && MB.voiceTalk.register)) return;
    if (!MB.voiceTalk || !MB.voiceTalk.register) return;
    MB.voiceTalk.register("vectocode", { text: "#vx-text", form: "#vx-form", view: "code", path: (id) => `/api/groups/${encodeURIComponent(S.groups[id] || S.proj?.group_id || id)}` });
    voiceDone = true;
  }

  // ---- artifacts ----
  function paintTabs() {
    const el = $("#vx-tabs");
    if (!el) return;
    const n = pending().length;
    el.innerHTML = allTabs().map(([id, label]) => `<button type="button" class="vx-tab" role="tab" id="vx-tab-${id}" aria-selected="${S.tab === id}" tabindex="${S.tab === id ? 0 : -1}" data-vc="tab" data-tab="${id}"${tabName(id) ? ` title="${esc(tabName(id))}"` : ""}>${esc(label)}${id === "decide" && n ? `<span class="vx-n">${n}</span>` : ""}</button>`).join("");
    el.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
    // The same tabs as one dropdown (shown on a phone only): the current one on the button, all of them in the menu.
    let dd = el.parentNode.querySelector(".vx-tabdd");
    if (!dd) { dd = document.createElement("div"); dd.className = "ch-ddwrap vx-tabdd"; el.parentNode.insertBefore(dd, el); }
    const cur = allTabs().find(([id]) => id === S.tab) || allTabs()[0];
    dd.innerHTML = `<button type="button" class="ch-dd" data-vc="tabdd" aria-haspopup="listbox" aria-expanded="false" aria-label="${esc(t("artAria"))}"><span class="ch-ddl">${esc(cur[1])}${cur[0] !== "decide" && n ? "" : ""}${cur[0] === "decide" && n ? ` <span class="vx-n">${n}</span>` : ""}</span><svg class="i ch-ddc" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg></button><div class="ch-ddm" role="listbox" hidden>${allTabs().map(([id, label]) => `<button type="button" class="ch-pl" role="option" data-vc="tab" data-tab="${id}" aria-selected="${S.tab === id}">${esc(label)}${id === "decide" && n ? ` <span class="vx-n">${n}</span>` : ""}</button>`).join("")}</div>`;
    // The soft fade shows only while more tabs wait on the right.
    const wrap = el.parentNode, fade = () => wrap.classList.toggle("fade", el.scrollWidth - el.clientWidth - el.scrollLeft > 2);
    if (!el.dataset.fade) { el.dataset.fade = "1"; el.addEventListener("scroll", fade, { passive: true }); window.addEventListener("resize", fade); }
    fade();
  }
  function paintArtifacts() {
    paintSteps();
    const body = $("#vx-abody");
    if (!body || S.screen !== "project") return;
    paintTabs();
    body.setAttribute("role", "tabpanel"); body.setAttribute("aria-labelledby", `vx-tab-${S.tab}`);
    const keep = body.scrollTop, same = body.dataset.tab === S.tab;
    body.dataset.tab = S.tab;
    if (!(S.tab === "files" && S.view)) delete body.dataset.view; // another tab drew over the board: the board must redraw when it comes back
    { const nt = $("#vx-vnote"); if (nt && S.view) S.view.note = nt.value; }
    if (S.tab === "files" && S.view) { const k = [S.view.id, S.view.v, S.view.state, S.pvWidth, S.view.busy, S.view.err].join("|"); if (body.dataset.view !== k) { body.dataset.view = k; body.innerHTML = viewerHtml(); } } // the open board keeps its frame and the typed note: only these things redraw it
    else if (S.tab === "files") { delete body.dataset.view; body.innerHTML = filesHtml(); }
    else if (S.tab === "decide") body.innerHTML = decideHtml();
    else if (S.tab === "changes") body.innerHTML = changesHtml();
    else if (S.tab === "preview") body.innerHTML = previewHtml();
    else if (S.tab === "hood") { const k = `hood:${S.id}`; if (body.dataset.parts !== k) { body.dataset.parts = k; body.innerHTML = ""; MB.codeHood.panel(body, S.proj || { id: S.id }); } }
    else if (S.tab === "env") { drawParts(body, [[t("tab_env"), "ready", { go: goSetup }]]); }
    else drawParts(body, [[t("deploy"), "deploy", { openProposals }], [t("partNeeds"), "needsApps"]]);
    if (same) body.scrollTop = keep;
    const fb = body.querySelector("textarea.vx-note"); if (fb && S.act) fb.focus({ preventScroll: true });
  }
  // The "Ready to build?" checklist: a row opens the place that holds it. Team: the team pane. Keys and apps, What the team knows: that Settings section.
  // Where it goes live: the Deploy tab (it holds Deploy and "It needs this"). Code home: the Deploy tab, where
  // "Put it on GitHub" is, once GitHub is joined; until then the Keys and apps section, where GitHub is joined.
  function goSetup(id, info) {
    if (id === "team") {
      if (S.teamShut) { S.teamShut = false; store.set("vb-vx-team", "open"); paintTeam(); paintChatHead(); MB.paneReclamp?.(); }
      S.pane = "team"; paintSwitch(); $("#vx-team")?.scrollIntoView?.({ block: "nearest" }); return;
    }
    if (id === "live" || (id === "code" && info && info.github)) { S.tab = "deploy"; S.pane = "art"; if (S.artShut) artOpen(true); paintSwitch(); const bd = $("#vx-abody"); if (bd) bd.dataset.parts = ""; paintArtifacts(); loadTab(); return; }
    S.settingsSection = id === "know" ? "know" : "keys";
    S.screen = "settings"; draw();
  }
  // After a deploy: turn "Show details" on (the proposals live there) and open the pull request screen for that branch.
  function openProposals(branch) {
    const p = S.proj || { id: S.id };
    if (!MB.codeHood || !MB.codeHood.setOn || !MB.codeHood.panel) { MB.toast(t("turnOnDetails")); return; }
    MB.codeHood.setOn(p, true);
    if (MB.codeHood.openProposal) MB.codeHood.openProposal(p, branch);
    S.tab = "hood"; S.pane = "art"; if (S.artShut) artOpen(true);
    const bd = $("#vx-abody"); if (bd) bd.dataset.parts = "";
    paintTop(); paintSwitch(); paintArtifacts();
  }
  function drawParts(body, list) {
    // Each part draws into its own box; a part that is missing shows a plain note instead.
    const key = `${S.tab}:${S.id}`;
    if (body.dataset.parts === key) return;
    body.dataset.parts = key;
    body.innerHTML = `<div class="vx-parts">${list.map(([title, fn], i) => `<section class="vx-part"><div class="vx-partbody" data-i="${i}"></div></section>`).join("")}</div>`;
    list.forEach(([title, fn, opts], i) => {
      const el = body.querySelector(`.vx-partbody[data-i="${i}"]`);
      const f = part(fn);
      if (!f) { el.innerHTML = stateBox(t("notAvail"), t("partNA", { title })); return; }
      try { f(el, S.proj || { id: S.id }, opts); } catch (err) { console.error(err); el.innerHTML = errorBox(t("partFail"), "tab-retry"); }
    });
  }
  const files = (d) => (d.files || []).length;
  function decideHtml() {
    if (S.decisions == null) return loadingBox(t("lookingDecide"));
    if (S.decErr && !S.decisions.length) return errorBox(S.decErr, "redec");
    const studioHtml = MB.codeStudio?.renderHtml?.(S.id) || "";
    const shown = (d) => !MB.codeStudio?.hasRunForDecision?.(d.id);
    const wait = pending().filter(shown), done = S.decisions.filter((d) => d.status !== "pending" && shown(d)).slice(0, 8);
    if (!studioHtml && !wait.length && !done.length) return stateBox(t("nothingDecide"), t("nothingDecideSub"));
    const head = wait.length ? `<h3 class="vx-h3">${esc(plural(wait.length, "thing1", "thingN"))}</h3>` : (studioHtml ? "" : `<h3 class="vx-h3">${esc(t("nothingWaiting"))}</h3>`);
    const cards = wait.map(decCard).join("");
    const old = done.length ? `<h3 class="vx-h3 vx-h3b">${esc(t("decided"))}</h3><div class="vx-card vx-rows">${done.map((d) => `<div class="vx-row vx-done"><span class="vx-rmain"><b class="vx-rt">${esc(d.title)}</b><span class="mb-sub vx-rs">${esc(w("done_", d.status) || d.status)}${d.note ? ` · ${esc(d.note)}` : ""}${d.decided_at ? ` · ${esc(ago(d.decided_at))}` : ""}</span></span></div>`).join("")}</div>` : "";
    return `<div class="vx-decide">${studioHtml}${head}${S.decErr ? `<div class="vx-err" role="alert">${esc(S.decErr)}</div>` : ""}${cards}${old}</div>`;
  }
  // What Approve will do, in one plain sentence that names exactly the thing on the card. Nothing here is taken from a Bot's own words.
  const shortSha = (x) => String(x || "").slice(0, 7);
  function actionOf(d) {
    const a = d.action;
    if (!a || typeof a !== "object" || !a.type) return null;
    const g = a.args || {}, by = d.built_by && botOf(d.built_by) ? botName(d.built_by) : t("aBot");
    if (a.type === "merge" && Number.isInteger(+g.n)) {
      const how = w("method_", g.method) || t("method_squash");
      return { kind: t("kind_merge"), will: t("mergeWill", { n: +g.n, how }), title: t("mergeTitle", { n: +g.n }), yes: t("mergeYes", { n: +g.n }) };
    }
    if (a.type === "revert" && g.sha) return { kind: t("kind_revert"), will: t("undoWill", { sha: shortSha(g.sha) }), title: t("undoTitle", { sha: shortSha(g.sha) }), yes: t("undoYes", { sha: shortSha(g.sha) }) };
    if (a.type === "rollback" && g.history_id) {
      const h = S.hist && S.hist[g.history_id], nm = h ? ((TARGET_NAME[h.target] || h.target) ? t("rbNamed", { target: TARGET_NAME[h.target] || h.target, when: ago(h.created) || t("anEarlierTime") }) : t("rbPlain", { when: ago(h.created) || t("anEarlierTime") })) : t("rbNone");
      return { kind: t("kind_rollback"), will: t(S.cardWay !== "copy" && (!h || h.target === "github") ? "rbWillMain" : "rbWill", { nm }), title: t("rbTitle"), yes: t("rbYes") };
    }
    if (a.type === "deploy" && TARGET_NAME[g.target]) {
      const to = TARGET_NAME[g.target];
      return { kind: t("kind_deploy"), will: g.target === "github" ? t(S.cardWay === "copy" ? "depWillGh" : "depWillMain") : t("depWill", { to }), title: t("depTitle", { to }), yes: t("depYes", { to }) };
    }
    if (a.type === "run" && d.kind === "run") return { run: true, kind: t("kind_run"), will: t("runWill") };
    return { unknown: true, kind: w("kind_", d.kind) || t("kindRequest"), will: t("unknownWill", { by }) };
  }
  function factsHtml(d) {
    const a = d.action;
    if (!a || !FACT_KINDS.includes(a.type)) return "";
    const f = S.facts[d.id];
    if (!f || (f.loading && !f.d)) return `<span class="mb-sub vx-rs" role="status">${esc(a.type === "run" ? t("readingRun") : t("readingFrom", { src: a.type === "revert" ? t("srcProject") : "GitHub" }))}</span>`;
    const x = f.d;
    if (f.err || !x || x.ok === false) return `<span class="vx-factbad" role="alert">${esc((x && x.note) || t("couldntRead"))}</span>`;
    const row = (k, v) => `<div class="vx-fact"><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`;
    let rows = "";
    if (x.type === "merge") {
      const ch = x.checks || {};
      rows = row(t("fTitle"), x.title || t("noTitle")) + row(t("fFromTo"), t("fromInto", { a: x.from || "?", b: x.to || "?" }))
        + (Number.isInteger(x.files) ? row(t("fFiles"), plural(x.files, "file1", "fileN")) : "")
        + (x.head ? row(t("fVersion"), String(x.head).slice(0, 7)) : "")
        + row(t("fChecks"), (w("chk_", ch.state) || t("chk_unknown")) + (ch.state === "failing" && (ch.failing || []).length ? `: ${ch.failing.join(", ")}` : ""))
        + (x.state && x.state !== "open" ? row(t("fState"), x.state === "merged" ? t("merged") : t("closed")) : "");
    } else if (x.type === "run") {
      // Everything here is the server's own words, except the reason, which is shown as the Bot's.
      const lang_ = lang();
      const keys = (x.keys || []).map((k) => (k.plain && (k.plain[lang_] || k.plain.en)) || k.name);
      rows = `<div class="vx-fact"><dt>${esc(t("fCmd"))}</dt><dd><pre class="vx-cmd"><code>${esc(x.cmd || "")}</code></pre></dd></div>`
        + row(t("fKeys"), keys.length ? keys.join(", ") : t("fNoKeys")) + (x.by ? row(t("fAskedBy"), x.by) : "")
        + (x.why ? row(t("fSays", { by: x.by || t("aBot") }), `\u201c${x.why}\u201d`) : "");
    } else if (x.type === "revert") {
      rows = row(t("fChange"), `${x.subject || t("noTitle")} (${x.short || ""})`) + (Number.isInteger(x.files) ? row(t("fFiles"), plural(x.files, "file1", "fileN")) : "");
    } else {
      rows = row(t("fEarlier"), `${TARGET_NAME[x.target] || x.target || t("earlierW")}${x.branch ? `, ${x.branch}` : ""}${x.created ? `, ${ago(x.created) || ""}` : ""}`);
    }
    return `<dl class="vx-facts">${rows}</dl>`;
  }
  // A card that asks to run a command: three ways to allow it, "Today" the main one, and Reject. Off until the card's facts are read.
  function runActs(d, busy) {
    const ready = !!(S.facts[d.id] && S.facts[d.id].d && S.facts[d.id].d.ok), off = busy || !ready ? "disabled" : "";
    const b = (mode, cls) => `<button type="button" class="mb-btn${cls}" data-vc="approve-run" data-did="${esc(d.id)}" data-mode="${mode}" ${off}>${esc(busy && mode === "today" ? t("workingDots") : t("run" + mode[0].toUpperCase() + mode.slice(1)))}</button>`;
    // A key for a code home or a host (GitHub, Vercel and the like) is only ever allowed once; the server refuses the others too.
    const only = !!(S.facts[d.id] && S.facts[d.id].d && S.facts[d.id].d.once_only);
    return `<div class="vx-acts vx-runacts">${only ? b("once", " primary") : `${b("once", "")}${b("today", " primary")}${b("always", "")}`}<button type="button" class="mb-btn vx-reject" data-vc="reject" data-did="${esc(d.id)}" ${busy ? "disabled" : ""}>${esc(t("reject"))}</button></div><span class="mb-sub vx-rs vx-runhint">${esc(t(only ? "runOnlyOnce" : "runHint"))}</span>`;
  }
  function decCard(d) {
    const by = d.built_by && botOf(d.built_by) ? `${botName(d.built_by)} · ${roleLabel((S.roles?.roles || []).find((r) => (r.bots || []).includes(d.built_by))?.role || "builder")}` : "";
    const busy = S.busy.has(d.id), act = S.act && S.act.id === d.id ? S.act : null;
    const err = S.actErr[d.id];
    const ao = actionOf(d), asking = S.cf === d.id && ao && !ao.unknown;
    const meta = [ao ? ao.kind : (w("kind_", d.kind) || t("kind_change")), by].filter(Boolean).join(" · ");
    const form = act ? `<div class="vx-noteform"><label class="vx-label" for="vx-note-${esc(d.id)}">${esc(act.kind === "changes" ? t("changesAsk") : t("whyOpt"))}</label>
        <textarea id="vx-note-${esc(d.id)}" class="mb-input vx-note" rows="3" maxlength="1000" data-did="${esc(d.id)}" placeholder="${esc(act.kind === "changes" ? t("changesPh") : t("reasonPh"))}">${esc(act.note || "")}</textarea>
        <div class="vx-btns"><button type="button" class="mb-btn ${act.kind === "reject" ? "vx-danger" : "primary"}" data-vc="send-act" data-did="${esc(d.id)}" ${busy ? "disabled" : ""}>${esc(act.kind === "changes" ? t("sendChanges") : t("reject"))}</button><button type="button" class="mb-btn" data-vc="cancel-act">${esc(t("cancel"))}</button></div></div>` : "";
    return `<article class="vx-card vx-dec" data-did="${esc(d.id)}"><div class="vx-dhead"><span class="vx-dface">${d.built_by ? face(d.built_by) : '<span class="vx-noface"></span>'}</span><span class="vx-rmain"><b class="vx-ct">${MB.u(d.title)}</b><span class="mb-sub vx-rs">${esc(meta)}</span></span></div>
      ${d.summary ? `<p class="vx-dsum">${MB.u(d.summary)}</p>` : ""}
      ${!ao && d.kind === "change" && d.status === "pending" ? `<div class="vx-will"><span class="mb-sub vx-rs">${esc(t("changeRecord"))}</span></div>` : ""}
      ${ao ? `<div class="vx-will"><span class="vx-willl">${esc(t("ifApprove"))}</span>${factsHtml(d)}<span class="vx-willt">${esc(ao.will)}</span>${by ? `<span class="mb-sub vx-rs">${esc(t("proposedBy", { by }))}</span>` : ""}</div>` : ""}
      ${d.preview_url ? `<a class="vx-link" href="${esc(d.preview_url)}" target="_blank" rel="noopener">${esc(t("openPreview"))} ${I.ext}</a>` : ""}
      ${files(d) || d.kind === "change" ? `<button type="button" class="vx-link vx-seefiles" data-vc="seefiles">${esc(t("seeChanges"))}</button>` : ""}
      ${err ? `<div class="vx-err" role="alert">${esc(err)}</div>` : ""}
      ${asking && !form ? `<div class="vx-confirm" role="alertdialog" aria-labelledby="vx-cft-${esc(d.id)}"><b class="vx-cft" id="vx-cft-${esc(d.id)}">${esc(ao.title)}</b><span class="vx-cfd">${esc(t("confirmNote"))}</span><div class="vx-btns"><button type="button" class="mb-btn primary" data-vc="approve-yes" data-did="${esc(d.id)}" ${busy ? "disabled" : ""}>${busy ? esc(t("workingDots")) : esc(ao.yes)}</button><button type="button" class="mb-btn" data-vc="approve-no" ${busy ? "disabled" : ""}>${esc(t("cancel"))}</button></div></div>` : ""}
      ${ao && ao.run && !form ? runActs(d, busy) : ""}
      ${(ao && ao.run && !form) ? "" : asking && !form ? "" : form || `<div class="vx-acts"><button type="button" class="mb-btn primary" data-vc="approve" data-did="${esc(d.id)}" ${busy || (ao && ao.unknown) ? "disabled" : ""}>${esc(t("approve"))}</button><button type="button" class="mb-btn" data-vc="ask" data-did="${esc(d.id)}" ${busy ? "disabled" : ""}>${esc(t("askChanges"))}</button><button type="button" class="mb-btn vx-reject" data-vc="reject" data-did="${esc(d.id)}" ${busy ? "disabled" : ""}>${esc(t("reject"))}</button></div>`}</article>`;
  }
  async function decide(did, kind, extra) {
    const note = (document.querySelector(`#vx-note-${CSS.escape(did)}`)?.value || S.act?.note || "").trim();
    if (kind === "changes" && !note) { S.actErr[did] = t("writeChange"); paintArtifacts(); return; }
    if (S.busy.has(did)) return;   // a second tap while it runs is held
    S.busy.add(did); S.actErr[did] = ""; paintArtifacts();
    try {
      // A merge goes only to the commit that was shown on the card: the head read with the facts is sent with Approve.
      const head = kind === "approve" ? S.facts[did]?.d?.head : null;
      const more = kind === "approve" && extra ? extra : null, body = kind === "approve" ? (head || more ? { ...(head ? { head } : {}), ...(more || {}) } : undefined) : kind === "changes" ? { note } : (note ? { note } : {});
      await MB.api("POST", `/api/vc/decisions/${encodeURIComponent(did)}/${kind}`, body);
      S.act = null; S.cf = null; MB.toast(kind === "approve" ? t("done_approved") : kind === "changes" ? t("sentTeam") : t("done_rejected"));
    } catch (err) { S.actErr[did] = fail(err); S.cf = null; if (/proposal changed/i.test(String(err && err.message || err))) loadFacts(did, true); }
    S.busy.delete(did);
    await loadDecisions();
    refreshList();
  }

  function diffHtml(patch) {
    const lines = String(patch || "").split("\n");
    if (lines.length && lines[lines.length - 1] === "") lines.pop();
    const out = [];
    for (const ln of lines) {
      if (/^(diff --git|index |--- |\+\+\+ |new file|deleted file|similarity|rename )/.test(ln)) continue;
      const h = /^@@ -\d+(?:,\d+)? \+(\d+)/.exec(ln);
      if (h) { out.push(`<div class="vx-dl hunk"><span class="vx-sg"></span><span class="vx-lt">${esc(t("fromLine", { n: h[1] }))}</span></div>`); continue; }
      if (ln.startsWith("\\")) continue;
      const k = ln[0] === "+" ? "add" : ln[0] === "-" ? "del" : "ctx";
      out.push(`<div class="vx-dl ${k}"><span class="vx-sg" aria-label="${esc(k === "add" ? t("added") : k === "del" ? t("removed") : t("unchanged"))}">${k === "add" ? "+" : k === "del" ? "−" : ""}</span><code class="vx-lt">${esc(k === "ctx" ? ln.replace(/^ /, "") : ln.slice(1)) || " "}</code></div>`);
    }
    return out.join("") || `<div class="mb-sub vx-fine">${esc(t("noLines"))}</div>`;
  }
  // The kind in one plain word, from what the Bot said it is and the file's format.
  const PIC = ["png", "jpg", "jpeg", "webp", "gif", "svg", "avif"], DOC = ["md", "txt", "docx", "doc", "odt", "pdf", "rtf"], SHEET = ["csv", "tsv", "xlsx", "xls", "ods"], SLIDES = ["pptx", "ppt", "odp"];
  function kindWord(a) {
    const f = String(a.format || "").toLowerCase(), ty = String(a.type || "").toLowerCase();
    if (a.kind === "design" || ty === "mockup" || ty === "board") return t("k_board");
    if (a.kind === "dashboard") return t("k_dash");
    if (a.kind === "whiteboard") return t("k_wb");
    if (a.kind === "canvas") return MB.t ? MB.t("Design") : "Design";
    if (PIC.includes(f)) return t("k_pic");
    if (SHEET.includes(f) || ty === "sheet") return t("k_sheet");
    if (SLIDES.includes(f)) return t("k_slides");
    if (DOC.includes(f) || ty === "document") return t("k_doc");
    if (f === "html") return t("k_page");
    return t("k_file");
  }
  // A board opens right in the project pane (tabs stay, Back returns to the list). Documents and sheets, comment pins and the Undo window stay in the full review.
  function viewerHtml() {
    const v = S.view, w = S.pvWidth, done = v.state && v.state !== "review";
    const fr = MB.frameRules || {};
    return `<div class="vx-preview vx-view"><div class="vx-pvbar"><button type="button" class="icon-btn" data-vc="vback" aria-label="${esc(t("backList"))}" title="${esc(t("backList"))}">${I.back}</button><b class="vx-vt">${esc(v.title)}</b>
        <div class="vx-seg" role="group" aria-label="${esc(t("pvWidth"))}"><button type="button" class="vx-segb" data-vc="pvw" data-w="phone" aria-pressed="${w === "phone"}">${I.phone}${esc(t("phone"))}</button><button type="button" class="vx-segb" data-vc="pvw" data-w="laptop" aria-pressed="${w === "laptop"}">${esc(t("laptop"))}</button></div></div>
      <div class="vx-frame ${w}"><iframe title="${esc(v.title)}" src="/api/artifacts/${+v.id}/v/${+v.v}${fr.paint || ""}" sandbox="${esc(fr.sandbox || "allow-scripts allow-popups")}" referrerpolicy="no-referrer"></iframe></div>
      ${v.err ? `<div class="mb-sub vx-err" role="alert">${esc(v.err)}</div>` : ""}
      ${done ? `<div class="mb-sub vx-fine">${esc(w2(v.state))}</div>` : `<div class="vx-vact"><textarea id="vx-vnote" rows="2" placeholder="${esc(t("changesPh"))}" aria-label="${esc(t("changesAsk"))}">${esc(v.note || "")}</textarea>
        <div class="vx-vbtns"><button type="button" class="mb-btn primary" data-vc="vapprove"${v.busy ? " disabled" : ""}>${esc(t("approve"))}</button><button type="button" class="mb-btn" data-vc="vchanges"${v.busy ? " disabled" : ""}>${esc(t("sendChanges"))}</button></div></div>`}
      <button type="button" class="mb-btn vx-vfull" data-vc="vfull" data-id="${+v.id}">${esc(t("fullReview"))}</button></div>`;
  }
  const w2 = (st) => w("s_", st) || st;
  async function viewDecide(decision) {
    const v = S.view; if (!v || v.busy) return;
    const note = ($("#vx-vnote")?.value || "").trim();
    v.note = ($("#vx-vnote")?.value || "");
    if (decision === "changes" && !note) { v.err = t("writeChange"); paintArtifacts(); return; }
    v.busy = true; v.err = ""; paintArtifacts();
    try {
      await MB.api("POST", `/api/artifacts/${v.id}/decide`, { version: v.v, decision, comment: note });
      v.state = decision === "approve" ? "approved" : "changes";
      const said = t(decision === "approve" ? "viewApproved" : "viewSent");
      const takeBack = async () => { try { await MB.api("POST", `/api/artifacts/${v.id}/undo`); v.state = "review"; paintArtifacts(); MB.toast(t("viewTaken")); } catch (e) { MB.toast(e.message || t("viewLate")); } };
      if (MB.undoToast) MB.undoToast(said, takeBack, 9000); else MB.toast(said);
      loadFiles(true);
    } catch (err) { v.err = fail(err); }
    v.busy = false; paintArtifacts();
  }
  function filesHtml() {
    if (S.files == null) return loadingBox(t("lookingFiles"));
    if (S.fErr && !S.files.length) return errorBox(S.fErr, "refiles");
    if (!S.files.length) return stateBox(t("noFiles"), t("noFilesSub"));
    return `<div class="vx-files-made"><h3 class="vx-h3">${esc(plural(S.files.length, "files1", "filesN"))}</h3>
      <div class="vx-card vx-rows">${S.files.map((a) => {
        const st = w("s_", a.state), wait = a.state === "review";
        const bits = [kindWord(a), a.bot || (a.botId ? botName(a.botId) : ""), ago(a.updatedAt)].filter(Boolean);
        return `<button type="button" class="vx-row vx-art" data-vc="openart" data-id="${+a.id}" aria-label="${esc(t("openThing", { title: a.title || kindWord(a) }))}">
          <span class="vx-artface">${face(a.botId, 28)}</span>
          <span class="vx-rmain"><b class="vx-rt">${esc(a.title || kindWord(a))}</b><span class="mb-sub vx-rs">${esc(bits.join(" · "))}${a.attached ? ` · ${esc(t("attached"))}` : ""}${st ? `<span class="vx-st-in${wait ? " wait" : ""}"> · ${esc(st)}</span>` : ""}</span></span>
          ${st ? `<span class="vx-artst${wait ? " wait" : ""}">${esc(st)}</span>` : ""}<span class="vx-chev">${I.chev}</span></button>`;
      }).join("")}</div></div>`;
  }
  function changesHtml() {
    if (S.changes == null) return loadingBox(t("comparing"));
    if (S.chErr && !(S.changes.files || []).length) return errorBox(S.chErr, "rechanges");
    const f = S.changes.files || [];
    if (!f.length) return stateBox(t("noChanges"), S.proj?.repo ? t("noChangesSub") : t("noRepo"));
    const add = f.reduce((n, x) => n + (+x.added || 0), 0), del = f.reduce((n, x) => n + (+x.removed || 0), 0);
    return `<div class="vx-changes"><h3 class="vx-h3">${esc(plural(f.length, "filesChanged1", "filesChangedN"))}</h3>
      <div class="mb-sub vx-fine vx-sum">${esc(t(add === 1 ? "lnAdd1" : "lnAddN", { n: add, d: del }))}</div>
      <div class="vx-card vx-files">${f.map((x, i) => {
        const on = S.open.has(x.path), st = t(x.status === "added" ? "st_added" : x.status === "deleted" ? "st_deleted" : x.status === "renamed" ? "st_renamed" : "st_changed");
        return `<div class="vx-file"><button type="button" class="vx-frow" data-vc="file" data-path="${esc(x.path)}" aria-expanded="${on}"><span class="vx-rmain"><code class="vx-fpath">${esc(x.path)}</code><span class="mb-sub vx-rs">${esc(st)}</span></span><span class="vx-pm"><span class="vx-pa">+${+x.added || 0}</span><span class="vx-pd">−${+x.removed || 0}</span></span><span class="vx-chev ${on ? "open" : ""}">${I.chev}</span></button>
          ${on ? `<div class="vx-diff" role="region" aria-label="${esc(t("changesIn", { path: x.path }))}">${diffHtml(x.patch)}</div>` : ""}</div>`;
      }).join("")}</div></div>`;
  }
  function previewHtml() {
    if (S.preview == null) return loadingBox(t("lookingPreview"));
    if (S.pvErr && !S.preview.url) return errorBox(S.pvErr, "repreview");
    const p = S.preview;
    if (!p.url) return stateBox(t("noPreview"), p.note || t("noPreviewSub"));
    const w = S.pvWidth;
    return `<div class="vx-preview"><div class="vx-pvbar"><div class="vx-seg" role="group" aria-label="${esc(t("pvWidth"))}"><button type="button" class="vx-segb" data-vc="pvw" data-w="phone" aria-pressed="${w === "phone"}">${I.phone}${esc(t("phone"))}</button><button type="button" class="vx-segb" data-vc="pvw" data-w="laptop" aria-pressed="${w === "laptop"}">${I.laptop}${esc(t("laptop"))}</button></div>
        <button type="button" class="icon-btn" data-vc="pvreload" aria-label="${esc(t("reloadPv"))}" title="${esc(t("reloadPv"))}">${I.refresh}</button></div>
      <div class="vx-frame ${w}"><iframe title="${esc(t("pvTitle"))}" src="${esc(p.url)}" sandbox="allow-scripts allow-forms" loading="lazy" referrerpolicy="no-referrer"></iframe></div>
      ${p.note ? `<div class="mb-sub vx-fine">${esc(p.note)}</div>` : ""}</div>`;
  }

  // ---- phone switch ----
  function paintSwitch() {
    const el = $("#vx-switch");
    if (!el) return;
    const n = pending().length;
    el.innerHTML = [["team", t("team")], ["chat", t("chat")], ["art", t("project")]].map(([id, l]) => `<button type="button" class="vx-sw" data-vc="pane" data-pane="${id}" aria-pressed="${S.pane === id}">${esc(l)}${id === "art" && n ? `<span class="vx-n">${n}</span>` : ""}</button>`).join("");
    host.querySelector(".vx")?.setAttribute("data-pane", S.pane);
    const ac = $("#vx-acount"); if (ac) { ac.hidden = !n; ac.textContent = n || ""; }
  }

  // ---- settings ----
  // One back arrow, in the page header. On a phone, inside a Settings section, it goes back to the list of sections; from the list (and on a laptop) it goes back to the project.
  function drawSettings() {
    const name = S.proj?.name || t("project");
    S.settingsCtl = null;
    host.innerHTML = `<div class="vx vx-page"><div class="vx-pagein vx-wide"><header class="vx-ph"><button type="button" class="icon-btn vx-iback" id="vx-sback" data-vc="back" aria-label="${esc(t("backTo", { name }))}" title="${esc(t("backTo", { name }))}">${I.back}</button><h1 class="vx-h1">${esc(t("settings"))}</h1></header><div class="mb-sub vx-lead">${esc(name)}</div><div id="vx-sbody"></div></div></div>`;
    const el = $("#vx-sbody"), f = part("settings");
    if (!f) { el.innerHTML = stateBox(t("notAvail"), t("settingsSoon")); return; }
    const onView = (v) => { const b = $("#vx-sback"); if (!b) return; const l = v === "sec" ? t("backSet") : t("backTo", { name }); b.setAttribute("aria-label", l); b.title = l; };
    try { S.settingsCtl = f(el, S.proj || { id: S.id }, { section: S.settingsSection, onView }) || null; S.settingsSection = null; } catch (err) { console.error(err); el.innerHTML = errorBox(t("pageFail"), "settings"); }
  }

  // ---- Max ----
  // The composer's Max button opens Settings on Spending, where Max mode lives.
  function openMax() { S.settingsSection = "spend"; S.screen = "settings"; draw(); }

  // ---------------------------------------------------------------- events
  function projMenu(btn) {
    const items = (S.projects || []).filter((p) => p.id !== S.id).map((p) => ({ label: p.name, onClick: () => open(p.id) }));
    MB.menu(btn, [...items, ...(items.length ? ["-"] : []), { label: t("allProjects"), onClick: toList }, { label: t("newProject"), icon: "plus", onClick: () => { S.screen = "new"; S.newName = ""; S.newRepo = ""; S.newTpl = ""; S.newErr = ""; setHash(null); draw(); } }], { label: t("projects") });
    if (S.projects == null) loadProjects();
  }
  function onClick(e) {
    const sb = e.target.closest?.("[data-studio]");
    if (sb && host.contains(sb) && MB.codeStudio?.onClick?.(sb, S.id, (paintOnly) => (paintOnly ? paintArtifacts() : loadDecisions()))) return;
    const b = e.target.closest("[data-vc]");
    if (!b || !host.contains(b)) return;
    const k = b.dataset.vc;
    switch (k) {
      case "new": S.screen = "new"; S.newName = ""; S.newRepo = ""; S.newTpl = ""; S.newErr = ""; return void draw();
      case "list": return void toList();
      case "reload": S.projects = null; return void drawList();
      case "open": return void open(b.dataset.id);
      case "repo": S.newRepo = b.dataset.repo; S.newTpl = ""; return void paintNew();
      case "projmenu": return void projMenu(b);
      case "settings": S.screen = "settings"; return void draw();
      case "back": if (S.screen === "settings" && S.settingsCtl && S.settingsCtl.back()) return; S.screen = "project"; return void draw();
      case "deploytab": S.tab = "deploy"; S.pane = "art"; if (S.artShut) artOpen(true); paintSwitch(); return void loadTab();
      case "afold": return void artOpen(S.artShut);
      case "fold": S.teamShut = !S.teamShut; store.set("vb-vx-team", S.teamShut ? "shut" : "open"); paintTeam(); paintChatHead(); return void MB.paneReclamp?.();
      case "autofill": return void autofill();
      case "confirm": return void confirmTeam();
      case "choose": return void chooseMenu(b, b.dataset.role);
      case "reroles": S.rolesErr = ""; S.roles = null; paintTeam(); return void loadRoles();
      case "reproj": S.projErr = ""; return void loadProject();
      case "regroup": S.groupErr = ""; return void loadGroup();
      case "redec": S.decErr = ""; return void loadDecisions();
      case "refiles": S.fErr = ""; S.files = null; paintArtifacts(); return void loadFiles();
      case "vback": S.view = null; return void paintArtifacts();
      case "vapprove": return void viewDecide("approve");
      case "vchanges": return void viewDecide("changes");
      case "vfull": { S.back = { id: S.id, tab: S.tab, pane: S.pane }; S.view = null; if (MB.review?.open) MB.review.open(+b.dataset.id, null, "code"); return; }
      case "wans": { const it = waitItems().find((i) => String(i.id) === b.dataset.wid); if (it && MB.waiting?.answer) { b.disabled = true; answered.add(String(it.id)); Promise.resolve(MB.waiting.answer(it, +b.dataset.k)).finally(() => { if ((MB.waiting.ordered?.() || []).some((x) => String(x.id) === String(it.id))) answered.delete(String(it.id)); paintWaiting(); }); } return; }
      case "wopen": { const it = waitItems().find((i) => String(i.id) === b.dataset.wid); if (it) MB.waiting?.open?.(it); return; }
      case "openart": { const a = (S.files || []).find((x) => +x.id === +b.dataset.id); if (a && a.kind === "board") { S.view = { id: +a.id, v: +(a.currentVersion || a.version || 1), title: a.title || kindWord(a), state: a.state, busy: false, err: "" }; paintArtifacts(); return; } } S.back = { id: S.id, tab: S.tab, pane: S.pane }; if (MB.review?.open) MB.review.open(+b.dataset.id, null, "code"); else location.hash = `view=review&a=${+b.dataset.id}`; return;
      case "rechanges": S.chErr = ""; S.changes = null; paintArtifacts(); return void loadChanges();
      case "repreview": S.pvErr = ""; S.preview = null; paintArtifacts(); return void loadPreview();
      case "tabdd": { const m = b.parentNode.querySelector(".ch-ddm"); m.hidden = !m.hidden; b.setAttribute("aria-expanded", String(!m.hidden)); return; }
      case "tab": { S.tab = b.dataset.tab; const bd = $("#vx-abody"); if (bd) bd.dataset.parts = ""; paintArtifacts(); return void loadTab(); }
      case "pane": S.pane = b.dataset.pane; paintSwitch(); if (S.pane === "art") { refreshLive(); refreshSetup(); } return;
      case "talk": return void MB.voiceTalk?.start("vectocode", S.id);
      case "max": return void openMax();
      case "newbot": return void MB._commands?.find((c) => c.id === "new-bot")?.run();
      case "approve": { const d = (S.decisions || []).find((x) => x.id === b.dataset.did), ao = d && actionOf(d); if (ao && !ao.unknown) { S.cf = d.id; S.actErr[d.id] = ""; if (FACT_KINDS.includes(d.action.type)) loadFacts(d.id, true); return void paintArtifacts(); } return void decide(b.dataset.did, "approve"); }
      case "approve-yes": return void decide(b.dataset.did, "approve");
      case "approve-run": { const m = b.dataset.mode; if (!["once", "today", "always"].includes(m)) return; const off = MB.work && MB.work.tzMinutes ? MB.work.tzMinutes() : -new Date().getTimezoneOffset(); return void decide(b.dataset.did, "approve", { mode: m, offset: off }); }
      case "approve-no": S.cf = null; return void paintArtifacts();
      case "ask": S.cf = null; S.act = { id: b.dataset.did, kind: "changes", note: "" }; S.actErr[b.dataset.did] = ""; return void paintArtifacts();
      case "reject": S.cf = null; S.act = { id: b.dataset.did, kind: "reject", note: "" }; S.actErr[b.dataset.did] = ""; return void paintArtifacts();
      case "cancel-act": S.act = null; return void paintArtifacts();
      case "send-act": return void decide(b.dataset.did, S.act?.kind || "changes");
      case "seefiles": S.tab = "changes"; return void loadTab();
      case "copycode": { const c = b.parentNode.querySelector("code")?.textContent || ""; Promise.resolve().then(() => navigator.clipboard.writeText(c)).then(() => { b.classList.add("copied"); setTimeout(() => b.classList.remove("copied"), 1000); }, () => MB.toast("Couldn't copy. Select the text and copy it by hand.")); return; }
      case "chatfile": { const p = b.dataset.path; S.tab = "changes"; S.pane = "art"; S.open.add(p); if (S.artShut) artOpen(true); paintSwitch(); paintArtifacts(); loadTab(); setTimeout(() => { const r = [...document.querySelectorAll("#vx-abody .vx-frow")].find((x) => x.dataset.path === p); r?.scrollIntoView({ block: "center" }); }, 60); return; }
      case "file": { const p = b.dataset.path; S.open.has(p) ? S.open.delete(p) : S.open.add(p); return void paintArtifacts(); }
      case "pvw": S.pvWidth = b.dataset.w; return void paintArtifacts();
      case "pvreload": { const f = $(".vx-frame iframe"); if (f) f.src = f.src; return; }
      case "tab-retry": return void loadTab();
      default: break;
    }
  }
  function onKey(e) {
    if (e.target.id === "vx-text" && e.key === "Enter" && !e.shiftKey && !e.isComposing && !matchMedia("(pointer: coarse)").matches) { e.preventDefault(); sendMessage(); return; }
    const tab = e.target.closest?.(".vx-tab");
    if (tab && (e.key === "ArrowRight" || e.key === "ArrowLeft")) {
      e.preventDefault();
      const ids = allTabs().map((t) => t[0]), i = ids.indexOf(tab.dataset.tab), n = ids[(i + (e.key === "ArrowRight" ? 1 : ids.length - 1)) % ids.length];
      S.tab = n; paintArtifacts(); $(`#vx-tab-${n}`)?.focus(); loadTab();
    }
  }
  function onInput(e) {
    if (e.target.id === "vx-newname") S.newName = e.target.value;
    else if (e.target.classList?.contains("vx-note") && S.act) S.act.note = e.target.value;
    else if (e.target.id === "vx-text") { e.target.style.height = "auto"; e.target.style.height = `${Math.min(e.target.scrollHeight, 160)}px`; }
  }
  // Drag a Bot onto a job (a mouse; a finger or the keyboard uses Choose).
  let dragBot = null;
  function wireDrag(el) {
    el.addEventListener("dragstart", (e) => { const c = e.target.closest?.(".vx-chip"); if (!c) return; dragBot = c.dataset.bot; try { e.dataTransfer.setData("text/plain", dragBot); e.dataTransfer.effectAllowed = "copy"; } catch { /* fine */ } c.classList.add("drag"); });
    el.addEventListener("dragend", () => { dragBot = null; el.querySelectorAll(".drag, .over").forEach((x) => x.classList.remove("drag", "over")); });
    el.addEventListener("dragover", (e) => { const r = e.target.closest?.(".vx-role"); if (!r || !dragBot) return; e.preventDefault(); el.querySelectorAll(".vx-role.over").forEach((x) => x !== r && x.classList.remove("over")); r.classList.add("over"); });
    el.addEventListener("dragleave", (e) => { const r = e.target.closest?.(".vx-role"); if (r && !r.contains(e.relatedTarget)) r.classList.remove("over"); });
    el.addEventListener("drop", (e) => {
      const r = e.target.closest?.(".vx-role"); if (!r || !dragBot) return;
      e.preventDefault(); const id = dragBot; dragBot = null; r.classList.remove("over");
      const role = r.dataset.role, cur = (S.roles?.roles.find((x) => x.role === role)?.bots) || [];
      if (!cur.includes(id)) setRole(role, id, true);
    });
  }

  // The app menu opens (the strip loses its thin class): the Team column folds by itself so the chat keeps its room (layout rule 4).
  const appEl = document.querySelector(".app");
  let wasRail = appEl ? appEl.classList.contains("rail") : true;
  if (appEl) new MutationObserver(() => {
    const rail = appEl.classList.contains("rail");
    if (wasRail && !rail && MB.state.view === "code" && wide.matches && S.screen === "project" && !S.teamShut) { S.teamShut = true; paintTeam(); }
    wasRail = rail;
  }).observe(appEl, { attributes: true, attributeFilter: ["class"] });
  wide.addEventListener?.("change", () => { if (isHere() && S.screen === "project") { paintTeam(); paintThread(); } });
  addEventListener("hashchange", () => {
    if (!isHere()) return;
    if (location.hash === "#view=code" && S.screen !== "list") { S.screen = "list"; S.id = null; clearInterval(poll); draw(); loadProjects(); }
  });
  MB.on?.("group", (e) => { if (isHere() && S.screen === "project" && e && S.proj?.group_id && (!e.groupId || e.groupId === S.proj.group_id)) { loadGroup(); refreshLive(); } });
  MB.on?.("artifact", () => refreshLive());
  document.addEventListener("visibilitychange", () => { if (!document.hidden) refreshLive(); });

  // The top bar's back arrow (app.js) asks here first. On a phone, inside Settings it takes one step back: a section to the list of sections, the list to the project.
  // Settings draws no arrow of its own at that width (code.css), so there is only this one.
  // Back from an artifact (artifacts.js) returns here, to the same project; the tab comes back through S.back.
  MB.codeReturnHash = () => (S.back?.id ? `view=code&id=${encodeURIComponent(S.back.id)}` : null);
  MB.codeBack = () => {
    if (!isHere() || !MB.narrow() || S.screen !== "settings") return false;
    if (S.settingsCtl && S.settingsCtl.back()) return true;
    S.screen = "project"; draw(); return true;
  };

  MB.view({
    id: "code", title: "VectoCode", order: 46, nav: false, hideInBox: true, layout: "full", header: false, icon: I.code,
    render(el) {
      host = el;
      el.className = `${el.className} vx-host`;
      el.addEventListener("click", onClick);
      el.addEventListener("keydown", onKey);
      el.addEventListener("input", onInput);
      el.addEventListener("submit", (e) => { e.preventDefault(); if (e.target.id === "vx-newform") createProject(); else if (e.target.id === "vx-form") sendMessage(); });
      wireDrag(el);
      const id = idFromHash();
      if (id) return void open(id);
      S.screen = "list";
      if (S.screen === "settings" || S.screen === "new") S.screen = "list";
      draw();
    },
  });
})();
