// VectoCode parts: Settings (five sections), Keys and apps, Ready to build, Environment, Deploy, Where it runs, Context, Max mode and Usage.
// Each one is `(el, project)`: it draws into el and talks to the /api/vc/... routes (docs/vectocode-build-contract.md).
// Secrets are write-only here: a value is sent once and is never kept, shown, logged or read back.
(() => {
  const esc = (x) => MB.esc(x);

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es", else English. Callers escape any vars they pass in. ----
  const T = {
    en: {
      wrong: "Something went wrong. Try again.", loading: "Loading…", couldNot: "Could not load this", tryAgain: "Try again", saved: "Saved", removed: "Removed", added: "Added", started: "Started", stopped: "Stopped",
      cancel: "Cancel", remove: "Remove", keep: "Keep", usedIn: "Used in", name: "Name", current: "Current",
      c_blue: "Blue", c_violet: "Slate", c_teal: "Teal", c_green: "Green", c_amber: "Amber", c_pink: "Pink", c_brown: "Brown",
      sc_preview: "Preview", sc_live: "Live", sc_both: "Both",
      net_none: "None", net_limited: "Limited", net_full: "Full", netAccess: "Network access", netW_none: "None: your terminal has no network at all.",
      netW_limited: "Limited: your terminal reaches only the sites listed here (the site and its sub-sites, web ports 80 and 443).", netW_full: "Full: your terminal reaches anything the server can reach.",
      removeQ: "Remove {name}?", ctxGone: "Its saved copy on the server is deleted.", whereUsed: "Where {name} is used", removeName: "Remove {name}",
      sitesReach: "Sites your terminal may reach", noSites: "No sites yet, so nothing can be reached.", siteAllow: "Site to allow", allowSite: "Allow site",
      termEnforced: "Enforced in your terminal and in the commands you allow. A Bot's own tools are not covered yet. If this server cannot build the wall, nothing runs and it says why.",
      nameUp: "Name, like API_TOKEN", varNamePh: "Name, like SITE_NAME", valuePh: "Value",
      errSite: "Type a site name like example.com.", errSites: "That is the most sites you can allow.", errVarName: "A variable name uses capital letters, numbers and underscores, and starts with a letter.",
      errVars: "That is the most variables you can add.", errSecName: "A secret name uses capital letters, numbers and underscores, and starts with a letter.", errValue: "Type the value to save.",
      deploy: "Deploy", connected: "Connected", connectFirst: "Connect first in Apps", stMergedHost: " · merged, your host publishes it", stMerged: " · merged into main", stNotLive: " · not live until merged",
      dotLive: " · live", dotPreview: " · preview", makeLive: "Make it live", lastSent: "Last sent", sent: "Sent", sentAs: "{lbl} as ", itMerged: ". It was merged into main.", itNotLive: ". It is not live yet.",
      hostPub: "Your connected host publishes from main. Check your live address.", noHost: "No live address is connected yet, so nothing is published. Connect one in Apps to put it online.", openGh: "Open on GitHub",
      twoLive: "To put it live, do these two things:", twoMain: "To put it in main, do these two things:", step1: "Open the proposal. It lists what changes.", step2: "When the checks pass, tap Merge.",
      step2Live: " Then it is live.", step2NoHost: " No live address is connected yet, so it will not be published.", openProposal: "Open the proposal",
      propNote: "Proposals are in Show details, under Under the hood. The button above turns Show details on for you.",
      sentVProd: "Sent to Vercel as production.", sentV: "Sent to Vercel.", previewC: "Preview:", vLive: "It goes live on your main address when the build is ready.", vNotLive: "It is not live on your main address until you promote it.",
      openPreview: "Open the preview", makeQ: "Make {x} live on your main address?", thisVersion: "this version",
      promoFacts: "It is {st} on Vercel. Your main address will show it. The one live now stays on Vercel, and you can go back to it from Earlier deploys.", askingV: "Asking Vercel about it...", yesLive: "Yes, make it live",
      prodQ: "Put it live on your main address (production)?", prodSub: "This sends your work to Vercel as production. Visitors to your main address will see it when the build is ready.", yesNow: "Yes, go live now",
      who: "Who may open it", savedOnly: "Saved. Not online yet. Nothing enforces this choice until putting it online at a real host is built.", linkAsk: "Anyone with this link can open it: {addr}. Your host may charge for this. Tap \"Anyone with the link\" again to confirm.",
      practiceAsk: "Practice only. Nothing goes online and nothing is charged.", practiceYes: "Run the practice", practiceDone: "Practice run done. Nothing went online and nothing was charged.", practiceRow: "Practice run (nothing went online)",
      stillNeeded: "Still needed", nothingNeeded: "Nothing is needed. You can deploy.", whereTo: "Where to", depTarget: "Deploy target", noPlaces: "No places to deploy yet", connectOne: "Connect one in Apps.",
      connectApps: "Connect in Apps", ghPut: "Put it on GitHub", ghQ: "Make a private GitHub project called {n} in your account?", ghSub: "It is private. Your project files are sent to it. Nothing goes online yet.", ghSubV: "It is private. Your project files are sent to it. Because Vercel is connected, Vercel will also be set up for it and will build it whenever you merge into the main line.", ghYes: "Yes, make it", ghDone: "Done. Your project is on GitHub as {r}.", ghVMade: "Vercel is set up for it too.", ghVFail: "Vercel could not be set up for it yet. Check that Vercel is linked to your GitHub, then deploy again.", ghAllow: "It is made. On GitHub, tap Configure next to VectoBots, add this project, and save. Then come back and tap Put it on GitHub again.", ghAllowBtn: "Open GitHub settings", cantSend: "{name} is connected, but this button cannot send your work there yet.", nothingOut: " Nothing goes out.", depNowQ: "Deploy to {name} now?",
      depNowSub: "Your work goes out when you tap Deploy now. Nothing goes out before.", depNow: "Deploy now", depTo: "Deploy to {name}", previewPar: " (preview)", prodBtn: "Put it live (production)", earlier: "Earlier deploys",
      noSend: "Nothing was sent.", keyHere: "Your {k} key is written in {f}. Take it out, or send anyway.", keyStep: "An earlier saved step still holds your {k} key ({f}). Sending now would send that step too.", stepOf: "a step of your work", sendAnyway: "Send anyway",
      itLive: "It is live on your main address.", sentTo: "Sent to {nm}.", sentToNot: "Sent to {nm}. It is not live yet.",
      howGoes: "How it goes", wayMain: "Straight to the main line", wayCopy: "As a copy, I finish it on GitHub", wayMainSub: "If your site is linked to GitHub, it goes live.", depMainSub: "Your work goes onto GitHub's main line when you tap Deploy now. Nothing goes out before.", onMain: "It is on GitHub's main line.", histMain: "On the main line", bringIn: "Bring it in and deploy", sendCopy: "Send as a copy instead",
      needsThis: "It needs this", needsSub: "Apps your project can use. You connect them yourself, in Apps.", coming: "Coming soon", notConn: "Not connected", notAvail: "This one cannot be connected yet. It is not available.",
      connectTitle: "Connect {title} in Apps", nothingNow: "Nothing needed right now", nothingNowSub: "If your project needs an app, it shows here.",
      whereRuns: "Where it runs", onMyComp: "On my computer", botsServer: "Your Bots work on the server for now.", notYet: "Not yet", onServer: "On the server", worksNight: "Works through the night, even when your computer is off.",
      freeDisk: " {size} free.", spaceHolds: " This project holds {used} of {limit}.", spaceNear: " It is close to its limit. Clear build files soon.", spaceOver: " It is over its limit, so a new terminal will not open. Clear build files or remove what you do not need.", keptServer: "Your work is kept on the server until you deploy it to GitHub.",
      k_drive: "Drive folder", k_md: "Text file", k_photo: "Photo", k_repo: "Code home", noRead: "Could not read that file.", reachCut: "Only the first {a} KB of {b} KB reaches your Bots. The rest is left out. Shorten a note or remove an item.",
      reachAll: "All of it ({a} KB) reaches your Bots.", driveOn: "Your Bots can open the files in your Drive folder when they need them. They only read; nothing is changed or copied for good.", driveOff: "Connect Google Drive in Apps so your Bots can open the files in this folder.", teamKnows: "What the team knows", knowSub: "Your Bots are told about these. A photo is listed by name only.", nothingAdded: "Nothing added yet",
      nothingAddedSub: "Add a folder, a file or a photo so the team knows what you know.", folderPh: "Folder link or id", folderAria: "Drive folder link", addFolder: "Add folder", errBig: "That file is too big. Keep it under 200 KB.",
      errPhotoType: "Use a PNG, JPEG or WebP photo.", errPhotoBig: "That photo is too big. Keep it under 5 MB.", errFolder: "Paste a folder link or id.",
      maxMode: "Max mode", turnOn: "Turn Max mode on to start.", noDisk: "There is not enough free space on the server.", overCap: "The most it could cost is above your cap. Raise the cap or use fewer helpers.",
      helper1: "1 helper · cap {c}", helperN: "{n} helpers · cap {c}", maxSub: "Several helpers work at once. You set the most it may spend.", on: "On", off: "Off", helpers: "Helpers", mostSpend: "Most it may spend (dollars)", likely: "Likely cost", toWord: "{a} to {b}",
      freeServer: "Free space on the server", notEnough: "Not enough. Max mode needs 2 GB free.", start: "Start", stopAll: "Stop all", recent: "Recent runs",
      today: "Today", allTime: "All time", byBot: "By Bot", noSpend: "No spending yet", noSpendSub: "Costs show up here once the team starts work.",
      projSettings: "Project settings",
      projName: "Project name", forWhat: "What it is for", forWhatAria: "What the project is for", colour: "Colour", saveChanges: "Save changes", notesTeam: "Notes for the team",
      notesPh: "Anything the team should always remember about this project", useMem: "Use my memory",
      sec_basics: "Basics", sec_keys: "Keys and apps", sec_know: "What the team knows", sec_spend: "Spending", sec_adv: "Advanced", stReady: "Ready",
      stWorking: "Working", stNeeded: "Needed", needed1: "1 needed", neededN: "{n} needed", pasteKey: "Paste a key", addBtn: "Add", keyAdded: "{label} added", keyRefused: "{label} was saved, but {service} said no. Check that you copied all of it.", stSaved: "Saved, not tested", stRefused: "Saved, but {service} said no", yourTerminal: "Your terminal", usedTermCmds: "Your terminal, and commands you allow", usedLive: "Your live site only", whichService: "Which service is this key for?", serviceName: "Service name, like Fish Audio",
      asksHead: "This project asks for", inProject: "In this project", cmdsHead: "Commands the team may run", cmdToday: "Today", cmdAlways: "Always", cmdNoKeys: "No keys", takeBack: "Take back {cmd}", botLink: "A Bot suggested this link", forAsk: "This key is for: {label}", dropAsk: "Dismiss {label}", getOne: "Get one", pasteWord: "Paste", connectWord: "Connect", keysNote: "Keys stay hidden once added.", learnMore: "Learn more", addByName: "Add by name", keyValue: "Value", noKeys: "Nothing asked for yet", keyName: "Key name",
      knowLine: "Your Bots read this.", memTip: "Off means only these notes.",
      rd_title: "Ready to build?", rd_team: "Team", rd_code: "Code home", rd_live: "Where it goes live", rd_set: "Set up", rd_optional: "Optional", kindKey: "Key (hidden)", kindSetting: "Setting (shown)",
    },
    es: {
      wrong: "Algo salió mal. Inténtalo de nuevo.", loading: "Cargando…", couldNot: "No se pudo cargar esto", tryAgain: "Intentar de nuevo", saved: "Guardado", removed: "Quitado", added: "Agregado", started: "Iniciado", stopped: "Detenido",
      cancel: "Cancelar", remove: "Quitar", keep: "Conservar", usedIn: "Se usa en", name: "Nombre", current: "Actual",
      c_blue: "Azul", c_violet: "Pizarra", c_teal: "Verde azulado", c_green: "Verde", c_amber: "Ámbar", c_pink: "Rosa", c_brown: "Café",
      sc_preview: "Vista previa", sc_live: "En vivo", sc_both: "Ambos",
      net_none: "Ninguna", net_limited: "Limitada", net_full: "Completa", netAccess: "Acceso a la red", netW_none: "Ninguna: tu terminal no tiene red.",
      netW_limited: "Limitada: tu terminal solo llega a los sitios de esta lista (el sitio y sus subsitios, puertos web 80 y 443).", netW_full: "Completa: tu terminal llega a todo lo que el servidor puede alcanzar.",
      ctxGone: "Se borra su copia guardada en el servidor.", removeQ: "¿Quitar {name}?", whereUsed: "Dónde se usa {name}", removeName: "Quitar {name}",
      sitesReach: "Sitios a los que tu terminal puede llegar", noSites: "Aún no hay sitios, así que no se puede llegar a nada.", siteAllow: "Sitio por permitir", allowSite: "Permitir sitio",
      termEnforced: "Se aplica en tu terminal y en los comandos que permitas. Las herramientas propias de un Bot aún no están cubiertas. Si este servidor no puede armar el cerco, no se ejecuta nada y dice por qué.",
      nameUp: "Nombre, como API_TOKEN", varNamePh: "Nombre, como SITE_NAME", valuePh: "Valor",
      errSite: "Escribe el nombre de un sitio, como ejemplo.com.", errSites: "Ese es el máximo de sitios que puedes permitir.", errVarName: "El nombre de una variable usa mayúsculas, números y guiones bajos, y empieza con una letra.",
      errVars: "Ese es el máximo de variables que puedes agregar.", errSecName: "El nombre de un secreto usa mayúsculas, números y guiones bajos, y empieza con una letra.", errValue: "Escribe el valor que quieres guardar.",
      deploy: "Publicar", connected: "Conectado", connectFirst: "Primero conéctalo en Apps", stMergedHost: " · fusionado, tu host lo publica", stMerged: " · fusionado en main", stNotLive: " · no está en vivo hasta que se fusione",
      dotLive: " · en vivo", dotPreview: " · vista previa", makeLive: "Ponerlo en vivo", lastSent: "Último envío", sent: "Enviado", sentAs: "{lbl} como ", itMerged: ". Se fusionó en main.", itNotLive: ". Aún no está en vivo.",
      hostPub: "Tu host conectado publica desde main. Revisa tu dirección en vivo.", noHost: "Aún no hay una dirección en vivo conectada, así que no se publica nada. Conecta una en Apps para ponerlo en línea.", openGh: "Abrir en GitHub",
      twoLive: "Para ponerlo en vivo, haz estas dos cosas:", twoMain: "Para pasarlo a main, haz estas dos cosas:", step1: "Abre la propuesta. Ahí se ve lo que cambia.", step2: "Cuando pasen las revisiones, toca Fusionar.",
      step2Live: " Después queda en vivo.", step2NoHost: " Aún no hay una dirección en vivo conectada, así que no se publicará.", openProposal: "Abrir la propuesta",
      propNote: "Las propuestas están en Mostrar detalles, dentro de Por dentro. El botón de arriba activa Mostrar detalles por ti.",
      sentVProd: "Enviado a Vercel como producción.", sentV: "Enviado a Vercel.", previewC: "Vista previa:", vLive: "Queda en vivo en tu dirección principal cuando la compilación esté lista.", vNotLive: "No está en vivo en tu dirección principal hasta que lo promuevas.",
      openPreview: "Abrir la vista previa", makeQ: "¿Poner {x} en vivo en tu dirección principal?", thisVersion: "esta versión",
      promoFacts: "Está {st} en Vercel. Tu dirección principal lo mostrará. La que está en vivo ahora se queda en Vercel y puedes volver a ella desde Publicaciones anteriores.", askingV: "Preguntándole a Vercel...", yesLive: "Sí, ponerlo en vivo",
      prodQ: "¿Ponerlo en vivo en tu dirección principal (producción)?", prodSub: "Esto envía tu trabajo a Vercel como producción. Quienes visiten tu dirección principal lo verán cuando la compilación esté lista.", yesNow: "Sí, publicar ahora",
      who: "Quién puede abrirlo", savedOnly: "Guardado. Aún no está en línea. Nada aplica esta elección hasta que exista publicar en un servidor real.", linkAsk: "Cualquiera con este enlace puede abrirlo: {addr}. Tu host podría cobrar por esto. Toca \"Cualquiera con el enlace\" otra vez para confirmar.",
      practiceAsk: "Solo práctica. Nada se publica y no se cobra nada.", practiceYes: "Hacer la práctica", practiceDone: "Práctica terminada. Nada se publicó y no se cobró nada.", practiceRow: "Práctica (nada se publicó)",
      stillNeeded: "Aún falta", nothingNeeded: "No falta nada. Puedes publicar.", whereTo: "A dónde", depTarget: "Destino de publicación", noPlaces: "Aún no hay lugares donde publicar", connectOne: "Conecta uno en Apps.",
      connectApps: "Conectar en Apps", ghPut: "Ponerlo en GitHub", ghQ: "¿Crear un proyecto privado de GitHub llamado {n} en tu cuenta?", ghSub: "Es privado. Se le envían los archivos de tu proyecto. Nada se publica todavía.", ghSubV: "Es privado. Se le envían los archivos de tu proyecto. Como Vercel está conectado, también se preparará Vercel para él y lo construirá cada vez que unas cambios a la línea principal.", ghYes: "Sí, crearlo", ghDone: "Listo. Tu proyecto está en GitHub como {r}.", ghVMade: "Vercel también quedó preparado.", ghVFail: "Todavía no se pudo preparar Vercel. Revisa que Vercel esté vinculado a tu GitHub y vuelve a publicar.", ghAllow: "Ya está creado. En GitHub, toca Configurar junto a VectoBots, agrega este proyecto y guarda. Luego vuelve y toca Ponerlo en GitHub otra vez.", ghAllowBtn: "Abrir ajustes de GitHub", cantSend: "{name} está conectado, pero este botón aún no puede enviar tu trabajo ahí.", nothingOut: " No sale nada.", depNowQ: "¿Publicar en {name} ahora?",
      depNowSub: "Tu trabajo sale cuando toques Publicar ahora. Antes no sale nada.", depNow: "Publicar ahora", depTo: "Publicar en {name}", previewPar: " (vista previa)", prodBtn: "Ponerlo en vivo (producción)", earlier: "Publicaciones anteriores",
      noSend: "No se envió nada.", keyHere: "Tu clave de {k} está escrita en {f}. Quítala, o envía de todos modos.", keyStep: "Un paso guardado anterior aún tiene tu clave de {k} ({f}). Enviar ahora también enviaría ese paso.", stepOf: "un paso de tu trabajo", sendAnyway: "Enviar de todos modos",
      itLive: "Está en vivo en tu dirección principal.", sentTo: "Enviado a {nm}.", sentToNot: "Enviado a {nm}. Aún no está en vivo.",
      howGoes: "Cómo sale", wayMain: "Directo a la línea principal", wayCopy: "Como copia, yo la termino en GitHub", wayMainSub: "Si tu sitio está vinculado a GitHub, sale en vivo.", depMainSub: "Tu trabajo pasa a la línea principal de GitHub cuando toques Publicar ahora. Antes no sale nada.", onMain: "Ya está en la línea principal de GitHub.", histMain: "En la línea principal", bringIn: "Traerlo y publicar", sendCopy: "Mejor enviarlo como copia",
      needsThis: "Necesita esto", needsSub: "Apps que tu proyecto puede usar. Las conectas tú mismo, en Apps.", coming: "Próximamente", notConn: "No conectado", notAvail: "Esta aún no se puede conectar. No está disponible.",
      connectTitle: "Conectar {title} en Apps", nothingNow: "No hace falta nada por ahora", nothingNowSub: "Si tu proyecto necesita una app, aparece aquí.",
      whereRuns: "Dónde corre", onMyComp: "En mi computadora", botsServer: "Por ahora tus Bots trabajan en el servidor.", notYet: "Aún no", onServer: "En el servidor", worksNight: "Trabaja toda la noche, aunque tu computadora esté apagada.",
      freeDisk: " {size} libres.", spaceHolds: " Este proyecto ocupa {used} de {limit}.", spaceNear: " Está cerca de su límite. Borra archivos de compilación pronto.", spaceOver: " Superó su límite, así que no se abrirá una terminal nueva. Borra archivos de compilación o quita lo que no necesites.", keptServer: "Tu trabajo se guarda en el servidor hasta que lo publiques en GitHub.",
      k_drive: "Carpeta de Drive", k_md: "Archivo de texto", k_photo: "Foto", k_repo: "Casa del código", noRead: "No se pudo leer ese archivo.", reachCut: "Solo los primeros {a} KB de {b} KB llegan a tus Bots. El resto se queda fuera. Acorta una nota o quita un elemento.",
      reachAll: "Todo ({a} KB) llega a tus Bots.", driveOn: "Tus Bots pueden abrir los archivos de tu carpeta de Drive cuando los necesiten. Solo leen; nada se cambia ni se copia para siempre.", driveOff: "Conecta Google Drive en Apps para que tus Bots puedan abrir los archivos de esta carpeta.", teamKnows: "Lo que sabe el equipo", knowSub: "Tus Bots se enteran de esto. De una foto solo se indica el nombre.", nothingAdded: "Aún no hay nada agregado",
      nothingAddedSub: "Agrega una carpeta, un archivo o una foto para que el equipo sepa lo que tú sabes.", folderPh: "Enlace o id de la carpeta", folderAria: "Enlace de la carpeta de Drive", addFolder: "Agregar carpeta", errBig: "Ese archivo es muy grande. Que pese menos de 200 KB.",
      errPhotoType: "Usa una foto PNG, JPEG o WebP.", errPhotoBig: "Esa foto es muy grande. Que pese menos de 5 MB.", errFolder: "Pega el enlace o el id de una carpeta.",
      maxMode: "Modo Max", turnOn: "Activa el modo Max para empezar.", noDisk: "No hay suficiente espacio libre en el servidor.", overCap: "Lo máximo que podría costar supera tu tope. Sube el tope o usa menos ayudantes.",
      helper1: "1 ayudante · tope {c}", helperN: "{n} ayudantes · tope {c}", maxSub: "Varios ayudantes trabajan a la vez. Tú defines lo máximo que pueden gastar.", on: "Activado", off: "Desactivado", helpers: "Ayudantes", mostSpend: "Lo máximo que puede gastar (dólares)", likely: "Costo probable", toWord: "{a} a {b}",
      freeServer: "Espacio libre en el servidor", notEnough: "No alcanza. El modo Max necesita 2 GB libres.", start: "Iniciar", stopAll: "Detener todo", recent: "Ejecuciones recientes",
      today: "Hoy", allTime: "Todo el tiempo", byBot: "Por Bot", noSpend: "Aún no hay gastos", noSpendSub: "Los costos aparecen aquí cuando el equipo empiece a trabajar.",
      projSettings: "Configuración del proyecto",
      projName: "Nombre del proyecto", forWhat: "Para qué sirve", forWhatAria: "Para qué sirve el proyecto", colour: "Color", saveChanges: "Guardar cambios", notesTeam: "Notas para el equipo",
      notesPh: "Cualquier cosa que el equipo deba recordar siempre sobre este proyecto", useMem: "Usar mi memoria",
      sec_basics: "Básico", sec_keys: "Claves y apps", sec_know: "Lo que sabe el equipo", sec_spend: "Gastos", sec_adv: "Avanzado", stReady: "Listo",
      stWorking: "Funciona", stNeeded: "Falta", needed1: "Falta 1", neededN: "Faltan {n}", pasteKey: "Pega una clave", addBtn: "Agregar", keyAdded: "{label} agregada", keyRefused: "{label} se guardó, pero {service} la rechazó. Revisa que la hayas copiado completa.", stSaved: "Guardada, sin probar", stRefused: "Guardada, pero {service} la rechazó", yourTerminal: "Tu terminal", usedTermCmds: "Tu terminal y los comandos que permitas", usedLive: "Solo tu sitio en vivo", whichService: "¿De qué servicio es esta clave?", serviceName: "Nombre del servicio, como Fish Audio",
      asksHead: "Este proyecto necesita", inProject: "En este proyecto", cmdsHead: "Comandos que el equipo puede ejecutar", cmdToday: "Hoy", cmdAlways: "Siempre", cmdNoKeys: "Sin claves", takeBack: "Quitar {cmd}", botLink: "Un Bot sugirió este enlace", forAsk: "Esta clave es para: {label}", dropAsk: "Descartar {label}", getOne: "Conseguir una", pasteWord: "Pegar", connectWord: "Conectar", keysNote: "Las claves quedan ocultas una vez agregadas.", learnMore: "Más información", addByName: "Agregar por nombre", keyValue: "Valor", noKeys: "Aún no pide nada", keyName: "Nombre de la clave",
      knowLine: "Tus Bots leen esto.", memTip: "Desactivado significa solo estas notas.",
      rd_title: "¿Listo para crear?", rd_team: "Equipo", rd_code: "Casa del código", rd_live: "Dónde se publica", rd_set: "Configurar", rd_optional: "Opcional", kindKey: "Clave (oculta)", kindSetting: "Ajuste (visible)",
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
  const plural = (n, one, many, vars) => (n === 1 ? t(one, vars) : t(many, { n, ...vars }));
  const base = (p) => `/api/vc/projects/${encodeURIComponent(p.id)}`;
  const fail = (err) => (err && err.message) || t("wrong");
  const money = (n) => "$" + (Number(n) || 0).toFixed(2);
  const disk = (mb) => (mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${Math.round(mb)} MB`);
  // The server sends times as milliseconds (or an ISO text): show them as a short plain date and time.
  const when = (t) => { const d = new Date(typeof t === "number" && t < 1e12 ? t * 1000 : t); return isNaN(d) || !t ? "" : d.toLocaleString(lang() === "es" ? "es-MX" : undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" }); };
  const HOST = /^[A-Za-z0-9.-]+$/, VAR = /^[A-Z_][A-Z0-9_]*$/;
  const COLORS = [["#4f8cff", "blue"], ["#7c5cff", "violet"], ["#2bb3d9", "teal"], ["#3fbf6f", "green"], ["#f2a93b", "amber"], ["#ec4899", "pink"], ["#9a6b3f", "brown"]];

  const CHECK = '<svg class="i" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>';
  const X = '<svg class="i" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  // The app's own icon style: 24 box, one stroke, round ends, no fill (the stroke is set in code-parts.css).
  const ic24 = (d, n) => `<svg class="i" viewBox="0 0 24 24" width="${n || 20}" height="${n || 20}" aria-hidden="true">${d}</svg>`;
  const P = {
    sliders: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
    key: '<circle cx="8" cy="15" r="4"/><path d="M11 12l8-8M16 7l3 3M14 9l2 2"/>',
    book: '<path d="M4 5a2 2 0 0 1 2-2h13v15H6a2 2 0 0 0-2 2z"/><path d="M4 20a2 2 0 0 0 2 1h13v-3"/>',
    coin: '<circle cx="12" cy="12" r="9"/><path d="M14.6 9.3c-.5-.8-1.4-1.3-2.6-1.3-1.5 0-2.6.8-2.6 2 0 2.9 5.2 1.4 5.2 4.2 0 1.2-1.1 2-2.6 2-1.2 0-2.2-.5-2.7-1.4M12 6.2V8M12 16v1.8"/>',
    gear: '<circle cx="12" cy="12" r="3"/><path d="M12 3v2.5M12 18.5V21M3 12h2.5M18.5 12H21M5.6 5.6l1.8 1.8M16.6 16.6l1.8 1.8M5.6 18.4l1.8-1.8M16.6 7.4l1.8-1.8"/>',
    chev: '<path d="M9 6l6 6-6 6"/>', down: '<path d="M6 9l6 6 6-6"/>', back: '<path d="M15 6l-6 6 6 6"/>',
    music: '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>',
    voice: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>',
    cloud: '<path d="M7.5 18.5a4.5 4.5 0 0 1-.4-8.98 6 6 0 0 1 11.3 1.6 3.7 3.7 0 0 1-.9 7.38z"/>',
    code: '<path d="M9 8l-4 4 4 4M15 8l4 4-4 4"/>',
    people: '<circle cx="9" cy="8" r="3"/><path d="M3.5 19a5.5 5.5 0 0 1 11 0M16 5.5a3 3 0 0 1 0 5.5M18 19a5.5 5.5 0 0 0-3-4.9"/>',
    rocket: '<path d="M5 15c-1.5 1.2-2 4-2 4s2.8-.5 4-2M12 15l-3-3c1-3.5 4.5-7.5 10-8 0 5.5-4.5 9-8 10zM9 12H5l2-3h3M12 15v4l3-2v-3"/>',
    ext: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    paste: '<rect x="6" y="5" width="12" height="16" rx="2"/><path d="M9 5V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v1"/>',
    brain: '<path d="M12 4a3 3 0 0 0-3 3 3 3 0 0 0-3 3 3 3 0 0 0 1.5 2.6A3 3 0 0 0 9 18a3 3 0 0 0 3 2zM12 4a3 3 0 0 1 3 3 3 3 0 0 1 3 3 3 3 0 0 1-1.5 2.6A3 3 0 0 1 15 18a3 3 0 0 1-3 2zM12 4v16"/>',
    sun: '<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6L7 7M17 17l1.4 1.4M5.6 18.4L7 17M17 7l1.4-1.4"/>',
    clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
    gauge: '<path d="M4 17a8 8 0 1 1 16 0"/><path d="M12 17l4-5"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.6 2.6 2.6 15.4 0 18M12 3c-2.6 2.6-2.6 15.4 0 18"/>',
  };
  const ICO = (k, n) => ic24(P[k] || P.key, n);

  // ---- shared pieces ----
  const wait = () => `<div class="cp-empty" role="status"><b>${esc(t("loading"))}</b></div>`;
  const problem = (msg, act = "retry") => `<div class="cp-empty" role="alert"><b>${esc(t("couldNot"))}</b><span class="cp-sub">${esc(msg)}</span><button type="button" class="mb-btn" data-act="${act}">${esc(t("tryAgain"))}</button></div>`;
  const note = (msg) => (msg ? `<div class="cp-msg" role="alert">${esc(msg)}</div>` : "");
  const lab = (t) => `<div class="cp-lab">${esc(t)}</div>`;
  const head = (t, o) => (o && o.nohead ? "" : o && o.labhead ? `<div class="cp-lab first">${esc(t)}</div>` : `<h2 class="cp-h${o && o.embedded ? " in" : ""}">${esc(t)}</h2>`);
  const sw = (on, act, label) => `<button type="button" class="cp-sw" role="switch" aria-checked="${on ? "true" : "false"}" aria-label="${esc(label)}" data-act="${act}"><i></i></button>`;

  // Makes a part: root div inside el, one draw function, one click handler, one input handler.
  function part(el, project, o, make) {
    const root = document.createElement("div");
    root.className = "cp" + (o && o.embedded ? " embedded" : "");
    el.replaceChildren(root);
    const s = { root, project, opts: o || {}, data: null, error: "", loadErr: "", busy: false, status: "" };
    s.draw = () => {
      if (!root.isConnected) return;
      const keep = document.activeElement && root.contains(document.activeElement) ? document.activeElement : null;
      const key = keep && (keep.id || keep.dataset.keep);
      const pos = keep && keep.selectionStart != null ? [keep.selectionStart, keep.selectionEnd] : null;
      root.innerHTML = s.loadErr ? problem(s.loadErr) : s.data ? m.render() : wait();
      if (key) {
        const n = root.querySelector(`[id="${CSS.escape(key)}"], [data-keep="${CSS.escape(key)}"]`);
        if (n) { n.focus({ preventScroll: true }); if (pos) try { n.setSelectionRange(pos[0], pos[1]); } catch {} }
      }
    };
    s.load = async () => {
      s.loadErr = "";
      try { s.data = await m.load(); } catch (err) { s.loadErr = fail(err); }
      s.draw();
    };
    // Runs a change: shows the sentence if it fails, a plain "Saved" if it works.
    s.act = async (fn, ok) => {
      if (s.busy) return;
      s.busy = true; s.error = ""; s.status = "";
      s.draw();
      try { await fn(); s.status = ok || ""; } catch (err) { s.error = fail(err); }
      s.busy = false;
      s.draw();
    };
    const m = make(s);
    root.addEventListener("click", (e) => {
      const b = e.target.closest("[data-act]");
      if (!b || b.disabled) return;
      if (b.dataset.act === "retry") { s.data = null; s.draw(); return s.load(); }
      if (m.click) m.click(b.dataset.act, b, e);
    });
    root.addEventListener("input", (e) => { if (m.input) m.input(e.target, e); });
    root.addEventListener("keydown", (e) => { if (m.key) m.key(e); });
    s.draw();
    s.load();
    return s;
  }

  // Where a variable or a secret is used: while trying changes (Preview), by the finished site (Live), or in both.
  const SCOPES = [["preview", "sc_preview"], ["live", "sc_live"], ["both", "sc_both"]];
  const scopeOf = (x) => (x && SCOPES.some(([k]) => k === x.scope) ? x.scope : "both");

  const NETS = [["none", "net_none"], ["limited", "net_limited"], ["full", "net_full"]];

  // =============================================================== Deploy
  function deploy(el, project, o) {
    return part(el, project, o, (s) => {
      let mk = false, allowUrl = "", asking = false, done = null, sent = null, prod = false, promo = null, vsent = null, linkAsk = false, blocked = null, asked = null, landed = null;
      const sub = (t) => `<div class="cp-sub">${t}</div>`;
      const vurl = (u) => (typeof u === "string" && /^https:\/\/[a-z0-9.-]+$/i.test(u) ? u : "");
      // A refusal because a key value is in the work: the facts name the keys (never their values). Quiet "Send anyway" sends again for those keys only.
      const keySays = (k) => t(k.where === "step" ? "keyStep" : "keyHere", { k: String(k.label || ""), f: k.file || t("stepOf") });
      const blockText = () => `${t("noSend")} ${blocked.keys.map(keySays).join(" ")}`;
      const send = async (body, nm) => {
        blocked = null; asked = null;
        try { return await MB.api("POST", base(project) + "/deploy", body); }
        catch (err) {
          // GitHub's main line moved on, clashed, or refused it: nothing was sent, and the person gets one clear choice.
          if (err && ["main_moved", "main_clash", "main_refused"].includes(err.code)) { asked = { code: err.code, msg: err.message, body, nm }; return null; }
          const ks = err && err.code === "keys_found" && Array.isArray(err.keys) ? err.keys.filter((k) => k && typeof k.name === "string").slice(0, 40) : [];
          if (!ks.length) throw err;
          blocked = { keys: ks, body, nm }; return null;
        }
      };
      const sendProd = async (body) => { const r = await send(body); if (!r) return; s.data = await MB.api("GET", base(project) + "/deploy"); vsent = r; sent = null; done = t("sentVProd"); };
      const sendGo = async (body, nm) => { const r = await send(body, nm); if (!r) return; s.data = await MB.api("GET", base(project) + "/deploy"); if (r.landed) { vsent = null; sent = null; done = null; landed = r; return; } landed = null; if (r.practice) { vsent = null; sent = null; done = t("practiceDone"); return; } if (r.target === "vercel") { vsent = r; sent = null; done = r.note || t("sentTo", { nm }); return; } vsent = null; sent = r.branch ? { branch: r.branch, url: r.proposal_url } : null; done = sent ? t("sentToNot", { nm }) : t("sentTo", { nm }); };
      const nameOf = (d) => { const t = d.targets.find((x) => x.id === d.chosen); return t ? t.name : ""; };
      return {
        load: () => MB.api("GET", base(project) + "/deploy"),
        render() {
          const d = s.data, tg = d.targets.find((x) => x.id === d.chosen), needs = d.needs || [];
          const ready = !!tg && tg.connected && tg.can_deploy !== false && !needs.length && !s.busy;
          const targets = d.targets.map((x) => x.not_yet ? `<button type="button" role="radio" aria-checked="false" class="cp-row cp-pick cp-later" disabled><span class="cp-grow"><span class="cp-t">${esc(x.name)}</span></span><span class="cp-notyet">${esc(t("notYet"))}</span></button>` : `<button type="button" role="radio" aria-checked="${x.id === d.chosen}" class="cp-row cp-pick${x.id === d.chosen ? " on" : ""}" data-act="target" data-id="${esc(x.id)}"><span class="cp-grow"><span class="cp-t">${esc(x.name)}</span>${sub(x.can_connect === false ? esc(x.note || "") : x.connected || x.can_prepare ? esc(x.note || t("connected")) : esc(t("connectFirst")))}</span>${x.id === d.chosen ? `<span class="cp-tick">${CHECK}</span>` : ""}</button>`).join("");
          const stateWord = (h) => (h.merged === true ? (d.host_connected ? t("stMergedHost") : t("stMerged")) : t("stNotLive"));
          const hist = (d.history || []).map((h) => {
            const dep = h.target === "vercel" && h.deployment ? h.deployment : null;
            const state = dep ? ` · ${esc(dep.state_words || dep.state || "")}${h.live ? t("dotLive") : h.preview ? t("dotPreview") : ""}` : "";
            const link = dep && vurl(dep.url) ? ` · <a href="${esc(vurl(dep.url))}" target="_blank" rel="noopener noreferrer">${esc(dep.url.replace("https://", ""))}</a>` : "";
            const go = dep && h.status === "done" && !h.live && dep.state !== "ERROR" ? `<button type="button" class="mb-btn sm" data-act="promo" data-h="${esc(h.id)}">${esc(t("makeLive"))}</button>` : "";
            return `<div class="cp-row"><div class="cp-grow"><div class="cp-t">${h.target === "practice" ? esc(t("practiceRow")) : esc(h.target)}</div>${sub(esc(when(h.created)) + (h.landed ? " · " + esc(t("histMain")) : "") + (h.branch && h.status === "done" && !dep ? stateWord(h) : "") + state + link)}${go ? `<div class="cp-btns">${go}</div>` : ""}</div><span class="cp-pill">${esc(h.status)}</span></div>`;
          }).join("");
          // A GitHub deploy only sends a branch. It is not live until the person opens the proposal and merges it.
          const last = vsent ? null : (d.history || []).find((h) => h.target === "github" && h.status === "done" && (h.branch || h.landed));
          const was = sent || (last && !last.landed ? { branch: last.branch, url: last.proposal_url, again: true, merged: last.merged === true } : null);
          const live = d.host_connected === true;
          const gh = (u) => (typeof u === "string" && u.startsWith("https://github.com/") ? u : "");
          const next = was && was.merged ? `<div class="d-card cp-card cp-next"><div class="cp-pad"><div class="cp-t">${esc(t("sentAs", { lbl: was.again ? t("lastSent") : t("sent") }))}<span class="cp-code">${esc(was.branch)}</span>${esc(t("itMerged"))}</div>
            ${sub(esc(live ? t("hostPub") : t("noHost")))}</div>
            <div class="cp-btns cp-pad">${gh(was.url) ? `<a class="mb-btn" href="${esc(gh(was.url))}" target="_blank" rel="noopener noreferrer">${esc(t("openGh"))}</a>` : ""}</div></div>`
          : was ? `<div class="d-card cp-card cp-next"><div class="cp-pad"><div class="cp-t">${esc(t("sentAs", { lbl: was.again ? t("lastSent") : t("sent") }))}<span class="cp-code">${esc(was.branch)}</span>${esc(t("itNotLive"))}</div>
            ${sub(esc(live ? t("twoLive") : t("twoMain")))}
            <ol class="cp-steps"><li>${esc(t("step1"))}</li><li>${esc(t("step2"))}${esc(live ? t("step2Live") : t("step2NoHost"))}</li></ol></div>
            <div class="cp-btns cp-pad"><button type="button" class="mb-btn primary" data-act="proposal" data-b="${esc(was.branch)}">${esc(t("openProposal"))}</button>${gh(was.url) ? `<a class="mb-btn" href="${esc(gh(was.url))}" target="_blank" rel="noopener noreferrer">${esc(t("openGh"))}</a>` : ""}</div>
            <div class="cp-pad">${sub(esc(t("propNote")))}</div></div>` : "";
          // Straight to the main line: the work is on GitHub's main line now (nothing to merge).
          const lnd = landed && !vsent ? `<div class="d-card cp-card cp-next"><div class="cp-pad"><div class="cp-t">${esc(t("onMain"))}</div></div>${gh(landed.url) ? `<div class="cp-btns cp-pad"><a class="mb-btn" href="${esc(gh(landed.url))}" target="_blank" rel="noopener noreferrer">${esc(t("openGh"))}</a></div>` : ""}</div>` : "";
          // GitHub's main line moved on, clashed or refused: nothing was sent. One clear choice (a copy is always the way out).
          const ask = asked ? `<div class="d-card cp-card cp-confirm"><div class="cp-pad"><div class="cp-t cp-plain">${esc(asked.msg || "")}</div></div><div class="cp-btns cp-pad">${asked.code === "main_moved" ? `<button type="button" class="mb-btn primary" data-act="bring" ${s.busy ? "disabled" : ""}>${esc(t("bringIn"))}</button>` : ""}<button type="button" class="mb-btn${asked.code === "main_moved" ? "" : " primary"}" data-act="copy-once" ${s.busy ? "disabled" : ""}>${esc(t("sendCopy"))}</button></div></div>` : "";
          // How a deploy to GitHub goes, kept for this project: straight to the main line (the default) or as a copy the person merges.
          const way = d.way === "copy" ? "copy" : "main";
          const ways = tg && tg.id === "github" && tg.connected ? `${lab(t("howGoes"))}<div class="d-card cp-card" role="radiogroup" aria-label="${esc(t("howGoes"))}">${[["main", "wayMain"], ["copy", "wayCopy"]].map(([k, w]) => `<button type="button" role="radio" aria-checked="${k === way}" class="cp-row cp-pick${k === way ? " on" : ""}" data-act="way" data-id="${k}"><span class="cp-grow"><span class="cp-t">${esc(t(w))}</span>${k === "main" ? `<span class="cp-sub">${esc(t("wayMainSub"))}</span>` : ""}</span>${k === way ? `<span class="cp-tick">${CHECK}</span>` : ""}</button>`).join("")}</div>` : "";
          // A Vercel deploy is a preview. It is not live on the main address until the person promotes it (its own tap).
          const vs = vsent && vurl(vsent.url) ? `<div class="d-card cp-card cp-next"><div class="cp-pad"><div class="cp-t">${esc(vsent.live ? t("sentVProd") : t("sentV"))} ${vsent.live ? "" : `${esc(t("previewC"))} <a href="${esc(vurl(vsent.url))}" target="_blank" rel="noopener noreferrer">${esc(vsent.url.replace("https://", ""))}</a>.`}</div>
            ${sub(esc(vsent.live ? t("vLive") : t("vNotLive")))}</div>
            <div class="cp-btns cp-pad"><a class="mb-btn primary" href="${esc(vurl(vsent.url))}" target="_blank" rel="noopener noreferrer">${esc(t("openPreview"))}</a>${vsent.live ? "" : `<button type="button" class="mb-btn" data-act="promo" data-h="${esc(vsent.id)}">${esc(t("makeLive"))}</button>`}</div></div>` : "";
          const pr = promo ? `<div class="d-card cp-card cp-confirm"><div class="cp-pad"><div class="cp-t">${esc(t("makeQ", { x: (promo.facts && promo.facts.url) || t("thisVersion") }))}</div>
            ${sub(promo.facts ? esc(t("promoFacts", { st: (promo.facts.state_words || "").toLowerCase() })) : esc(t("askingV")))}</div>
            <div class="cp-btns cp-pad"><button type="button" class="mb-btn primary" data-act="promo-go" ${promo.facts && promo.facts.ready && !s.busy ? "" : "disabled"}>${esc(t("yesLive"))}</button><button type="button" class="mb-btn" data-act="promo-cancel">${esc(t("cancel"))}</button></div></div>` : "";
          const pq = prod && ready && tg && tg.id === "vercel" ? `<div class="d-card cp-card cp-confirm"><div class="cp-pad"><div class="cp-t">${esc(t("prodQ"))}</div>${sub(esc(t("prodSub")))}</div><div class="cp-btns cp-pad"><button type="button" class="mb-btn primary" data-act="prod-go">${esc(t("yesNow"))}</button><button type="button" class="mb-btn" data-act="prod-cancel">${esc(t("cancel"))}</button></div></div>` : "";
          // Who may open it once it is online. Private by default; "anyone with the link" asks twice. Saved only today.
          const aud = tg && tg.id !== "github" && tg.id !== "vercel" ? `${lab(t("who"))}<div class="d-card cp-card" role="radiogroup" aria-label="${esc(t("who"))}">${(d.audiences || []).map((x) => `<button type="button" role="radio" aria-checked="${x.id === d.audience}" class="cp-row cp-pick${x.id === d.audience ? " on" : ""}" data-act="aud" data-id="${esc(x.id)}"><span class="cp-grow"><span class="cp-t">${esc(x.name)}</span></span>${x.id === d.audience ? `<span class="cp-tick">${CHECK}</span>` : ""}</button>`).join("")}</div>${linkAsk ? `<div class="cp-pad cp-sub" role="status">${esc(t("linkAsk", { addr: (((s.data.history || []).find((h) => h.practice_url || (h.target !== "github" && h.url)) || {}).practice_url || ((s.data.history || []).find((h) => h.target !== "github" && h.url) || {}).url || "the address it gets") }))}</div>` : ""}<div class="cp-pad cp-sub">${esc(t("savedOnly"))}</div>` : "";
          return `${head(t("deploy"), s.opts)}${note(s.error)}${blocked ? note(blockText()) : ""}
          ${done ? `<div class="cp-status" role="status">${esc(done)}</div>` : ""}
          ${vs}${pr}
          ${lnd}${ask}
          ${next}
          ${lab(t("stillNeeded"))}
          <div class="d-card cp-card">${needs.length ? needs.map((n) => `<div class="cp-row"><div class="cp-grow"><div class="cp-t cp-plain">${esc(n)}</div></div></div>`).join("") : `<div class="cp-row"><div class="cp-grow"><div class="cp-t cp-plain cp-ok">${CHECK}${esc(t("nothingNeeded"))}</div></div></div>`}</div>
          ${lab(t("whereTo"))}
          <div class="d-card cp-card" role="radiogroup" aria-label="${esc(t("depTarget"))}">${targets || `<div class="cp-pad cp-none"><b>${esc(t("noPlaces"))}</b>${sub(esc(t("connectOne")))}</div>`}</div>
          ${ways}
          ${tg && !tg.connected && !tg.can_prepare && tg.can_connect !== false ? `<div class="cp-btns"><button type="button" class="mb-btn" data-act="apps">${esc(t("connectApps"))}</button></div>` : ""}
          ${tg && tg.connected && tg.can_deploy === false ? `<div class="cp-pad cp-sub" role="status">${esc(tg.note || t("cantSend", { name: tg.name }))}${esc(t("nothingOut"))}</div>` : ""}
          ${d.can_create_repo ? (mk ? `<div class="d-card cp-card cp-confirm"><div class="cp-pad"><div class="cp-t">${esc(t("ghQ", { n: d.repo_name }))}</div>${sub(esc(t((d.targets || []).some((x) => x.id === "vercel" && x.connected) ? "ghSubV" : "ghSub")))}</div><div class="cp-btns cp-pad"><button type="button" class="mb-btn primary" data-act="mk-go" ${s.busy ? "disabled" : ""}>${esc(t("ghYes"))}</button><button type="button" class="mb-btn" data-act="mk-cancel">${esc(t("cancel"))}</button></div></div>` : `<div class="cp-btns"><button type="button" class="mb-btn primary" data-act="mk-ask">${esc(t("ghPut"))}</button></div>`) : ""}
          ${allowUrl ? `<div class="cp-pad cp-sub" role="status">${esc(t("ghAllow"))}</div><div class="cp-btns"><a class="mb-btn" href="${esc(allowUrl)}" target="_blank" rel="noopener noreferrer">${esc(t("ghAllowBtn"))}</a></div>` : ""}
          ${aud}
          ${asking && ready ? `<div class="d-card cp-card cp-confirm"><div class="cp-pad"><div class="cp-t">${esc(t("depNowQ", { name: nameOf(d) }))}</div>${sub(esc(tg && tg.id === "practice" ? t("practiceAsk") : tg && tg.id === "github" && way === "main" ? t("depMainSub") : t("depNowSub")))}</div><div class="cp-btns cp-pad"><button type="button" class="mb-btn primary" data-act="go">${esc(tg && tg.id === "practice" ? t("practiceYes") : t("depNow"))}</button><button type="button" class="mb-btn" data-act="cancel">${esc(t("cancel"))}</button></div></div>`
            : `<div class="cp-btns"><button type="button" class="mb-btn primary" data-act="ask" ${ready ? "" : "disabled"}>${tg ? `${esc(t("depTo", { name: tg.name }))}${tg.id === "vercel" ? esc(t("previewPar")) : ""}` : esc(t("deploy"))}</button>${tg && tg.id === "vercel" && ready ? `<button type="button" class="mb-btn" data-act="prod-ask">${esc(t("prodBtn"))}</button>` : ""}${blocked ? `<button type="button" class="mb-btn" data-act="anyway" ${s.busy ? "disabled" : ""}>${esc(t("sendAnyway"))}</button>` : ""}</div>`}
          ${pq}
          ${hist ? `${lab(t("earlier"))}<div class="d-card cp-card">${hist}</div>` : ""}`;
        },
        click(a, b) {
          const d = s.data;
          if (a === "apps") return openApps();
          if (a === "proposal") { if (s.opts.openProposals) s.opts.openProposals(b.dataset.b); return; }
          if (a === "mk-ask") { mk = true; done = null; return s.draw(); }
          if (a === "mk-cancel") { mk = false; return s.draw(); }
          if (a === "mk-go") {
            mk = false;
            return s.act(async () => {
              const r = await MB.api("POST", base(project).replace(/\/deploy$/, "") + "/create-repo", { confirm: "create", name: d.repo_name });
              allowUrl = r && r.state === "needs_allow" && typeof r.allow_url === "string" && r.allow_url.startsWith("https://github.com/") ? r.allow_url : "";
              done = r && r.state === "copying" ? t("ghDone", { r: r.repo }) + (r.vercel === "made" ? " " + t("ghVMade") : r.vercel === "failed" ? " " + t("ghVFail") : "") : null;
              s.data = await MB.api("GET", base(project) + "/deploy");
            });
          }
          if (a === "ask") { asking = true; prod = false; done = null; blocked = null; asked = null; landed = null; return s.draw(); }
          if (a === "way") { const id = b.dataset.id; asked = null; return s.act(async () => { await MB.api("PUT", base(project) + "/deploy/way", { way: id }); d.way = id; }); }
          if (a === "bring" || a === "copy-once") {
            const as = asked; if (!as) return;
            const body = a === "bring" ? { ...as.body, bring_in: true } : { ...as.body, way: "copy" };
            if (a !== "bring") delete body.bring_in;
            return s.act(() => sendGo(body, as.nm));
          }
          if (a === "cancel") { asking = false; return s.draw(); }
          if (a === "prod-ask") { prod = true; asking = false; done = null; blocked = null; return s.draw(); }
          if (a === "prod-cancel") { prod = false; return s.draw(); }
          if (a === "prod-go") {
            prod = false;
            return s.act(() => sendProd({ target: "vercel", confirm: "vercel", environment: "production", confirm_production: "production" }));
          }
          if (a === "promo") {
            promo = { hid: b.dataset.h, facts: null }; s.draw();
            return s.act(async () => { const f = await MB.api("GET", `${base(project)}/deploy/vercel/${encodeURIComponent(promo.hid)}`); promo.facts = { url: (f.deployment || {}).url, state_words: (f.deployment || {}).state_words, ready: !!f.ready }; });
          }
          if (a === "promo-cancel") { promo = null; return s.draw(); }
          if (a === "promo-go") {
            const hid = promo && promo.hid; promo = null;
            return s.act(async () => { const r = await MB.api("POST", base(project) + "/deploy/promote", { history_id: hid, confirm: "production" }); s.data = await MB.api("GET", base(project) + "/deploy"); vsent = null; done = (r && r.note) || t("itLive"); });
          }
          if (a === "aud") {
            const id = b.dataset.id, confirm = id === "link" && linkAsk;
            if (id === "link" && !confirm) { linkAsk = true; return s.draw(); }
            linkAsk = false;
            return s.act(async () => { await MB.api("PUT", base(project) + "/deploy/audience", { who: id, confirm_link: confirm }); d.audience = id; });
          }
          if (a === "target") { asking = false; blocked = null; const id = b.dataset.id; return s.act(async () => { await MB.api("PUT", base(project) + "/deploy/target", { target: id }); d.chosen = id; }); }
          if (a === "anyway") {
            const bl = blocked; if (!bl) return;
            asking = false; prod = false;
            const body = { ...bl.body, allow_keys: bl.keys.map((k) => k.name) };
            return s.act(() => (body.environment === "production" ? sendProd(body) : sendGo(body, bl.nm)));
          }
          if (a === "go") {
            asking = false; const id = d.chosen, nm = nameOf(d);
            return s.act(() => sendGo({ target: id, confirm: id }, nm));
          }
        },
      };
    });
  }

  // Open the Apps screen, where the person connects an app. Nothing is connected for them.
  const openApps = () => { if (MB.openApps) MB.openApps(); else if (MB.openView) MB.openView("apps"); };

  // =============================================================== It needs this (apps the project may use)
  function needsApps(el, project, o) {
    return part(el, project, o, (s) => {
      const sub = (t) => `<div class="cp-sub">${t}</div>`;
      const state = (a) => (a.connected ? [t("connected"), "ok"] : a.coming ? [t("coming"), ""] : [t("notConn"), ""]);
      return {
        load: async () => { const d = await MB.api("GET", base(project) + "/needs-apps"); return { apps: Array.isArray(d) ? d : (d && d.apps) || [] }; },
        render() {
          const apps = s.data.apps;
          return `${head(t("needsThis"), s.opts)}${sub(esc(t("needsSub")))}
          ${apps.length ? apps.map((a) => { const [st, k] = state(a); return `<div class="d-card cp-card cp-app" data-app="${esc(a.id)}"><div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(a.title)}</div>${sub(esc(a.why))}</div><span class="cp-pill${k ? " " + k : ""}">${esc(st)}</span></div>
            ${a.connected ? "" : a.coming ? `<div class="cp-pad">${sub(esc(t("notAvail")))}</div>` : `<div class="cp-btns cp-pad"><button type="button" class="mb-btn" data-act="apps" aria-label="${esc(t("connectTitle", { title: a.title }))}">${esc(t("connectApps"))}</button></div>`}</div>`; }).join("")
            : `<div class="d-card cp-card"><div class="cp-pad cp-none"><b>${esc(t("nothingNow"))}</b>${sub(esc(t("nothingNowSub")))}</div></div>`}`;
        },
        click(a) { if (a === "apps") openApps(); },
      };
    });
  }

  // =============================================================== Where it runs
  function runsOn(el, project, o) {
    return part(el, project, o, (s) => {
      const sub = (t) => `<div class="cp-sub">${t}</div>`;
      return {
        load: () => MB.api("GET", base(project) + "/runs-on"),
        render() {
          const d = s.data, c = d.computer || {}, free = d.server && d.server.free_disk_mb, sp = d.server && d.server.space;
          const spaceText = sp && sp.limit_mb ? t("spaceHolds", { used: disk(sp.used_mb), limit: disk(sp.limit_mb) }) + (sp.state === "near" ? t("spaceNear") : sp.state === "over" ? t("spaceOver") : "") : "";
          const row = (k, t, text) => `<button type="button" role="radio" aria-checked="${d.where === k}" class="cp-row cp-pick${d.where === k ? " on" : ""}" data-act="where" data-k="${k}"><span class="cp-grow"><span class="cp-t">${t}</span>${sub(text)}</span>${d.where === k ? `<span class="cp-tick">${CHECK}</span>` : ""}</button>`;
          // "On my computer" is not built yet (switching the terminal off is not it), so it cannot be chosen.
          const later = `<button type="button" role="radio" aria-checked="false" class="cp-row cp-pick cp-later" disabled><span class="cp-grow"><span class="cp-t">${esc(t("onMyComp"))}</span>${sub(esc(t("botsServer")))}</span><span class="cp-pill">${esc(t("notYet"))}</span></button>`;
          return `${head(t("whereRuns"), s.opts)}${note(s.error)}
          <div class="d-card cp-card" role="radiogroup" aria-label="${esc(t("whereRuns"))}">
            ${row("server", esc(t("onServer")), `${esc(t("worksNight"))}${free != null ? esc(t("freeDisk", { size: disk(free) })) : ""}${esc(spaceText)}`)}
            ${later}</div>
          ${sub(esc(t("keptServer")))}`;
        },
        click(a, b) { if (a === "where") { const k = b.dataset.k; if (k !== "server" || k === s.data.where) return; return s.act(async () => { await MB.api("PUT", base(project) + "/runs-on", { where: k }); s.data.where = k; }); } },
      };
    });
  }

  // =============================================================== Context
  const kindOf = (k) => (["drive", "md", "photo", "repo"].includes(k) ? t(`k_${k}`) : k);
  const bytes = (n) => (n >= 1048576 ? `${(n / 1048576).toFixed(1)} MB` : n >= 1024 ? `${Math.round(n / 1024)} KB` : n ? `${n} B` : "");
  function context(el, project, o) {
    return part(el, project, o, (s) => {
      let driveOpen = false, drive = "", ask = "";
      const sub = (t) => `<div class="cp-sub">${t}</div>`;
      const reload = async () => { s.data = await MB.api("GET", base(project) + "/context"); if (s.opts.onChange) s.opts.onChange(); };
      const readFile = (f, mode) => new Promise((ok, no) => { const r = new FileReader(); r.onerror = () => no(new Error(t("noRead"))); r.onload = () => ok(r.result); mode === "text" ? r.readAsText(f) : r.readAsDataURL(f); });
      return {
        load: () => MB.api("GET", base(project) + "/context"),
        render() {
          const items = (s.data.items || s.data || []);
          const list = (Array.isArray(items) ? items : []).map((i) => ask === i.id ? `<div class="cp-row cp-ask"><div class="cp-grow"><div class="cp-t">${esc(t("removeQ", { name: i.name || i.ref }))}</div>${sub(esc(t("ctxGone")))}</div><div class="cp-btns"><button type="button" class="mb-btn danger" data-act="rm-yes" data-id="${esc(i.id)}">${esc(t("remove"))}</button><button type="button" class="mb-btn" data-act="rm-no">${esc(t("keep"))}</button></div></div>` : `<div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(i.name || i.ref)}</div>${sub(esc(kindOf(i.kind)) + (bytes(i.size) ? " · " + bytes(i.size) : ""))}</div><button type="button" class="mb-btn sm" data-act="rm" data-id="${esc(i.id)}" aria-label="${esc(t("removeName", { name: i.name || i.ref }))}">${esc(t("remove"))}</button></div>`).join("");
          // Each Bot's instructions hold about 8 KB of this. A long note or many notes are cut at the end, and the screen says how much got through.
          const rc = s.data.reach, kb = (n) => (n / 1024).toFixed(n < 10240 ? 1 : 0);
          const reach = rc && rc.cut ? `<div class="cp-pad cp-sub" role="status">${esc(t("reachCut", { a: kb(rc.sent), b: kb(rc.total) }))}</div>` : rc && rc.total > 0 && !s.opts.nohead ? `<div class="cp-pad cp-sub">${esc(t("reachAll", { a: kb(rc.total) }))}</div>` : "";
          const hasDrive = (Array.isArray(items) ? items : []).some((i) => i.kind === "drive");
          const driveNote = hasDrive ? `<div class="cp-pad cp-sub" role="status">${esc(t(s.data.drive && s.data.drive.connected ? "driveOn" : "driveOff"))}</div>` : "";
          return `${s.opts.nohead ? "" : head(t("teamKnows"), s.opts) + sub(esc(t("knowSub")))}${reach}${driveNote}${note(s.error)}${s.status ? `<div class="cp-status" role="status">${esc(s.status)}</div>` : ""}
          <div class="d-card cp-card">${list || `<div class="cp-pad cp-none"><b>${esc(t("nothingAdded"))}</b>${sub(esc(t("nothingAddedSub")))}</div>`}</div>
          <div class="cp-btns cp-three"><button type="button" class="mb-btn" data-act="drive" aria-expanded="${driveOpen}">${esc(t("k_drive"))}</button><button type="button" class="mb-btn" data-act="md">${esc(t("k_md"))}</button><button type="button" class="mb-btn" data-act="photo">${esc(t("k_photo"))}</button></div>
          ${driveOpen ? `<div class="d-card cp-card"><div class="cp-form"><input class="mb-input" id="cp-drive" autocomplete="off" autocapitalize="off" placeholder="${esc(t("folderPh"))}" aria-label="${esc(t("folderAria"))}" value="${esc(drive)}" /><button type="button" class="mb-btn" data-act="drive-add" ${s.busy ? "disabled" : ""}>${esc(t("addFolder"))}</button></div></div>` : ""}
          <input type="file" id="cp-md" accept=".md,.markdown,.txt,text/markdown,text/plain" hidden /><input type="file" id="cp-photo" accept="image/png,image/jpeg,image/webp" hidden />`;
        },
        input(x) {
          if (x.id === "cp-drive") drive = x.value;
          else if (x.id === "cp-md" && x.files[0]) {
            const f = x.files[0]; x.value = "";
            if (f.size > 200 * 1024) { s.error = t("errBig"); return s.draw(); }
            s.act(async () => { const text = await readFile(f, "text"); await MB.api("POST", base(project) + "/context", { kind: "md", name: f.name, text }); await reload(); }, t("added"));
          } else if (x.id === "cp-photo" && x.files[0]) {
            const f = x.files[0]; x.value = "";
            if (!/^image\/(png|jpeg|webp)$/.test(f.type)) { s.error = t("errPhotoType"); return s.draw(); }
            if (f.size > 5 * 1024 * 1024) { s.error = t("errPhotoBig"); return s.draw(); }
            s.act(async () => { const url = await readFile(f, "url"); await MB.api("POST", base(project) + "/context", { kind: "photo", name: f.name, data_base64: String(url).split(",")[1] || "" }); await reload(); }, t("added"));
          }
        },
        key(e) { if (e.key === "Enter" && e.target.id === "cp-drive") { e.preventDefault(); s.root.querySelector('[data-act="drive-add"]').click(); } },
        click(a, b) {
          if (a === "drive") { driveOpen = !driveOpen; return s.draw(); }
          if (a === "md") return s.root.querySelector("#cp-md").click();
          if (a === "photo") return s.root.querySelector("#cp-photo").click();
          if (a === "drive-add") { const ref = drive.trim(); if (!ref) { s.error = t("errFolder"); return s.draw(); } drive = ""; driveOpen = false; return s.act(async () => { await MB.api("POST", base(project) + "/context", { kind: "drive", ref }); await reload(); }, t("added")); }
          if (a === "rm") { ask = b.dataset.id; return s.draw(); }
          if (a === "rm-no") { ask = ""; return s.draw(); }
          if (a === "rm-yes") { const id = b.dataset.id; ask = ""; return s.act(async () => { await MB.api("DELETE", `${base(project)}/context/${encodeURIComponent(id)}`); await reload(); }, t("removed")); }
        },
      };
    });
  }

  // =============================================================== Max mode
  function max(el, project, o) {
    return part(el, project, o, (s) => {
      let est = null, estErr = "", cap = "", timer = 0;
      const sub = (t) => `<div class="cp-sub">${t}</div>`;
      const getEst = async () => {
        estErr = "";
        try { est = await MB.api("GET", `${base(project)}/max/estimate?helpers=${s.data.helpers}`); } catch (err) { est = null; estErr = fail(err); }
      };
      const save = () => MB.api("PUT", base(project) + "/max", { on: !!s.data.on, helpers: s.data.helpers, cap_usd: Number(s.data.cap_usd) });
      return {
        async load() {
          const [d, runs] = await Promise.all([MB.api("GET", base(project) + "/max"), MB.api("GET", base(project) + "/max/runs").catch(() => ({ runs: [] }))]);
          d.helpers = Math.min(4, Math.max(1, d.helpers || 2)); d.cap_usd = d.cap_usd || 10; d.runs = runs.runs || runs || [];
          cap = String(d.cap_usd); s.data = d; await getEst(); return d;
        },
        render() {
          const d = s.data, hi = est ? est.estimate_usd_high : null, over = est && hi > Number(d.cap_usd), diskBad = est && !est.disk_ok;
          const why = !d.on ? t("turnOn") : diskBad ? t("noDisk") : over ? t("overCap") : "";
          const runs = (Array.isArray(d.runs) ? d.runs : []).slice(0, 5).map((r) => `<div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(plural(r.helpers, "helper1", "helperN", { c: money(r.cap_usd) }))}</div>${sub(esc(when(r.started)))}</div><span class="cp-pill">${esc(r.status)}</span></div>`).join("");
          return `${head(t("maxMode"), s.opts)}${sub(esc(t("maxSub")))}${note(s.error)}${s.status ? `<div class="cp-status" role="status">${esc(s.status)}</div>` : ""}
          <div class="d-card cp-card"><div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(t("maxMode"))}</div>${sub(esc(d.on ? t("on") : t("off")))}</div>${sw(d.on, "on", t("maxMode"))}</div>
            <div class="cp-pad cp-field"><div class="cp-sublab nopad">${esc(t("helpers"))}</div><div class="cp-seg four" role="radiogroup" aria-label="${esc(t("helpers"))}">${[1, 2, 3, 4].map((n) => `<button type="button" role="radio" aria-checked="${d.helpers === n}" class="cp-opt${d.helpers === n ? " on" : ""}" data-act="helpers" data-n="${n}">${n}</button>`).join("")}</div></div>
            <div class="cp-pad cp-field"><label class="cp-sublab nopad" for="cp-cap">${esc(t("mostSpend"))}</label><input class="mb-input" id="cp-cap" type="text" inputmode="numeric" pattern="[0-9]*" min="1" max="100000" step="1" value="${esc(cap)}" /></div>
            <div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(t("likely"))}</div>${estErr ? sub(esc(estErr)) : ""}</div><div class="cp-fig">${est ? esc(t("toWord", { a: money(est.estimate_usd_low), b: money(est.estimate_usd_high) })) : "…"}</div></div>
            <div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(t("freeServer"))}</div>${diskBad ? sub(esc(t("notEnough"))) : ""}</div><div class="cp-fig">${est ? esc(disk(est.free_disk_mb)) : "…"}</div></div></div>
          ${why ? `<div class="cp-sub cp-why" role="status">${esc(why)}</div>` : ""}
          <div class="cp-btns"><button type="button" class="mb-btn primary" data-act="start" ${why || !est || s.busy ? "disabled" : ""}>${esc(t("start"))}</button><button type="button" class="mb-btn danger cp-stop" data-act="stop" ${s.busy ? "disabled" : ""}>${esc(t("stopAll"))}</button></div>
          ${runs ? `${lab(t("recent"))}<div class="d-card cp-card">${runs}</div>` : ""}`;
        },
        input(x) { if (x.id === "cp-cap") { cap = x.value; const n = Number(x.value); if (n >= 1 && n <= 100000) { s.data.cap_usd = Math.round(n); clearTimeout(timer); timer = setTimeout(async () => { try { await save(); await getEst(); s.draw(); } catch (err) { s.error = fail(err); s.draw(); } }, 500); } } },
        click(a, b) {
          const d = s.data;
          if (a === "on") return s.act(async () => { d.on = !d.on; try { await save(); } catch (err) { d.on = !d.on; throw err; } });
          if (a === "helpers") return s.act(async () => { d.helpers = +b.dataset.n; await save(); await getEst(); });
          if (a === "start") return s.act(async () => { await MB.api("POST", base(project) + "/max/start"); d.runs = (await MB.api("GET", base(project) + "/max/runs")).runs || []; }, t("started"));
          if (a === "stop") return s.act(async () => { await MB.api("POST", base(project) + "/max/stop-all"); d.runs = (await MB.api("GET", base(project) + "/max/runs")).runs || []; }, t("stopped"));
        },
      };
    });
  }

  // =============================================================== Keys and apps (one paste box, one list, one folded Advanced)
  const HELP = "https://robbendana.github.io/VectoBots-Help/";
  const safeHttps = (u) => (typeof u === "string" && /^https:\/\/[^\s"'<>]+$/.test(u) ? u : "");
  const askText = (a) => (a && a.label && typeof a.label === "object" ? a.label[lang()] || a.label.en || "" : String((a && a.label) || ""));
  // What the project uses, in plain words, with the status the server worked out: a key is Working only after its service said yes.
  function keyRows(asks) {
    return (asks || []).map((a) => ({ ...a, text: askText(a), status: ["working", "saved", "refused", "connected", "needed"].includes(a.status) ? a.status : "needed" }));
  }
  const loadKeys = async (project) => {
    const [k, st, cm] = await Promise.all([MB.api("GET", base(project) + "/keys"), MB.api("GET", base(project) + "/settings"), MB.api("GET", base(project) + "/team/commands").catch(() => null)]);
    return { asks: Array.isArray(k) ? k : (k && k.asks) || [], env: (st && st.environment) || { vars: [], secrets: [] }, cmds: (cm && Array.isArray(cm.commands) && cm.commands) || [] };
  };
  // What is still asked for: a key a Bot asked for and nobody pasted yet, or an app a Bot asked for that is not joined. GitHub and Vercel have their own lines in Ready to build?.
  const needCount = (d) => keyRows(d.asks).filter((r) => r.status === "needed" && r.ask === true && r.id !== "github" && r.id !== "vercel").length;
  // Where a key is used comes from its scope: the terminal and allowed commands, or the live site only.
  const usedWords = (r) => t(r.used_in.includes("commands") ? "usedTermCmds" : r.used_in.includes("live") ? "usedLive" : "yourTerminal");
  const needWord = (n) => (n === 1 ? t("needed1") : t("neededN", { n }));
  const DOTS = "••••••••";

  function keysApps(el, project, o) {
    return part(el, project, o, (s) => {
      let paste = "", msgNote = null, adv = false, nName = "", nValue = "", nKind = "key", ask = "", held = "", heldChoices = [], heldService = "", forId = "";
      const sub = (x) => `<div class="cp-sub">${x}</div>`;
      const changed = () => { if (s.opts.onChange) s.opts.onChange(); };
      const putScope = (kind, n, k) => {
        const e = s.data.env;
        if (kind === "var") return s.act(async () => { const vars = e.vars.map((v) => (v.name === n ? { ...v, scope: k } : v)); await MB.api("PATCH", base(project) + "/settings", { environment: { vars } }); e.vars = vars; }, t("saved"));
        return s.act(async () => { await MB.api("PUT", `${base(project)}/secrets/${encodeURIComponent(n)}`, { scope: k }); const c = e.secrets.find((x) => x.name === n); if (c) c.scope = k; }, t("saved"));
      };
      const STATE = { working: ["stWorking", "ok"], saved: ["stSaved", "mute"], refused: ["stRefused", "bad"], connected: ["connected", "ok"], needed: ["stNeeded", "need"] };
      const row = (r) => {
        const [w, cls] = STATE[r.status] || STATE.needed, word = t(w, { service: r.service_name || r.text });
        const link = r.status === "needed" && r.kind === "key" ? safeHttps(r.get_url) : "";
        const acts = r.status !== "needed" ? "" : r.kind === "app"
          ? (r.coming ? "" : `<button type="button" class="mb-btn sm" data-act="apps">${ICO("ext", 16)}<span>${esc(t("connectWord"))}</span></button>`)
          : `${link ? `<a class="mb-btn sm" href="${esc(link)}" target="_blank" rel="noopener noreferrer">${ICO("ext", 16)}<span>${esc(t("getOne"))}</span></a>` : ""}<button type="button" class="mb-btn sm" data-act="paste-to"${r.ask ? ` data-ask="${esc(r.ask_id || "")}"` : ""}>${ICO("paste", 16)}<span>${esc(t("pasteWord"))}</span></button>`;
        // Under "Get one": where the link goes, in plain text, and who suggested it unless it is the server's own link for a known service.
        const where = link && r.get_host ? `<div class="cp-sub kx-where">${esc(r.get_host)}${r.link_own ? "" : `<br><span class="kx-mute">${esc(t("botLink"))}</span>`}</div>` : "";
        // Where a saved key is used, in the server's words.
        const used = r.kind === "key" && r.status !== "needed" && Array.isArray(r.used_in) && r.used_in.length ? `<div class="cp-sub kx-used">${esc(usedWords(r))}</div>` : "";
        return `<div class="cp-row kx-row"><span class="kx-ico" aria-hidden="true">${ICO(r.icon || "key")}</span><div class="cp-grow"><div class="cp-t">${esc(r.text)}</div>${used}${acts ? `<div class="kx-acts">${acts}</div>` : ""}${where}</div><span class="kx-end"><span class="kx-st ${cls}"><i class="kx-dot" aria-hidden="true"></i>${esc(word)}</span>${r.ask && r.ask_id ? `<button type="button" class="cp-x" data-act="drop-ask" data-ask="${esc(r.ask_id)}" aria-label="${esc(t("dropAsk", { label: r.text }))}" title="${esc(t("dropAsk", { label: r.text }))}">${X}</button>` : ""}</span></div>`;
      };
      // The service of a key the app could not name: the open asks to pick from, or a name typed by the person.
      const whichBox = () => `<div class="d-card cp-card kx-which"><div class="cp-form"><div class="cp-sublab nopad">${esc(t("whichService"))}</div>
          ${heldChoices.length ? `<div class="kx-acts">${heldChoices.map((c, i) => `<button type="button" class="mb-btn sm" data-act="pick" data-i="${i}">${esc(askText(c))}</button>`).join("")}</div>` : ""}
          <input class="mb-input" id="kx-svc" autocomplete="off" spellcheck="false" maxlength="40" placeholder="${esc(t("serviceName"))}" aria-label="${esc(t("serviceName"))}" value="${esc(heldService)}" />
          <div class="cp-btns"><button type="button" class="mb-btn primary" data-act="svc-add" ${s.busy ? "disabled" : ""}>${esc(t("addBtn"))}</button><button type="button" class="mb-btn" data-act="svc-no">${esc(t("cancel"))}</button></div></div></div>`;
      // Saves a key the app named (or that the person named), then shows the true status the server found.
      const saveKey = async (key, name, extra) => {
        const r = await MB.api("PUT", `${base(project)}/secrets/${encodeURIComponent(name)}`, { value: key, scope: "both", ...extra });
        s.data = await loadKeys(project);
        const a = s.data.asks.find((x) => x.kind === "key" && x.name === name), label = a ? askText(a) : name;
        msgNote = r && r.status === "refused" ? { ok: false, text: t("keyRefused", { label, service: (r && r.service_name) || label }) } : { ok: true, text: t("keyAdded", { label }) };
        changed();
      };
      const advRows = () => {
        const e = s.data.env;
        const all = [...e.secrets.map((k) => ({ kind: "secret", name: k.name, scope: scopeOf(k) })), ...e.vars.map((v) => ({ kind: "var", name: v.name, value: v.value, scope: scopeOf(v) }))];
        return all.map((r) => ask === r.name
          ? `<div class="cp-row cp-ask"><div class="cp-grow"><div class="cp-t">${esc(t("removeQ", { name: r.name }))}</div></div><div class="cp-btns"><button type="button" class="mb-btn danger" data-act="rm-yes" data-n="${esc(r.name)}" data-kind="${r.kind}">${esc(t("remove"))}</button><button type="button" class="mb-btn" data-act="rm-no">${esc(t("keep"))}</button></div></div>`
          : `<div class="cp-row kx-arow"><div class="cp-grow"><div class="cp-t cp-code kx-nv"><span class="kx-n">${esc(r.name)}</span><span class="kx-eq">=</span>${r.kind === "var" ? `<span class="kx-val">${esc(r.value == null ? "" : r.value)}</span>` : `<span class="kx-dots" role="img" aria-label="${esc(t("keyValue"))}: ${esc(DOTS)}">${DOTS}</span>`}</div></div>
            <label class="kx-scope"><span class="cp-sub">${esc(t("usedIn"))}</span><select class="mb-input cp-scope" data-n="${esc(r.name)}" data-kind="${r.kind}" aria-label="${esc(t("whereUsed", { name: r.name }))}">${SCOPES.map(([k, w]) => `<option value="${k}"${r.scope === k ? " selected" : ""}>${esc(t(w))}</option>`).join("")}</select></label>
            <button type="button" class="cp-x" data-act="rm" data-n="${esc(r.name)}" aria-label="${esc(t("removeName", { name: r.name }))}" title="${esc(t("removeName", { name: r.name }))}">${X}</button></div>`).join("");
      };
      // What the owner allowed the team to run: the command, the keys by plain name, "Today" or "Always", and a way to take it back. Nothing when empty.
      const cmdRows = () => {
        const L = lang(), list = s.data.cmds || [];
        if (!list.length) return "";
        return `<div class="kx-cmds"><div class="cp-sublab">${esc(t("cmdsHead"))}</div>${list.map((c) => {
          const keys = (c.keys || []).map((k) => (k.plain && (k.plain[L] || k.plain.en)) || k.name);
          return `<div class="cp-row kx-arow kx-crow"><div class="cp-grow"><div class="cp-t cp-code kx-cmd">${esc(c.cmd)}</div><div class="cp-sub">${esc(keys.length ? keys.join(", ") : t("cmdNoKeys"))}</div></div>
            <span class="kx-when">${esc(t(c.mode === "always" ? "cmdAlways" : "cmdToday"))}</span>
            <button type="button" class="cp-x" data-act="cmd-rm" data-id="${esc(c.id)}" aria-label="${esc(t("takeBack", { cmd: c.cmd }))}" title="${esc(t("takeBack", { cmd: c.cmd }))}">${X}</button></div>`;
        }).join("")}</div>`;
      };
      return {
        load: () => loadKeys(project),
        render() {
          const rows = keyRows(s.data.asks), asked = rows.filter((r) => r.ask), rest = rows.filter((r) => !r.ask);
          const target = forId && asked.find((r) => r.ask_id === forId);
          return `${note(s.error)}
          <form class="kx-paste" id="kx-form" autocomplete="off" onsubmit="return false"><input class="mb-input kx-key" id="kx-key" type="password" placeholder="${esc(t("pasteKey"))}" aria-label="${esc(t("pasteKey"))}" autocomplete="off" name="vb-key" data-1p-ignore data-lpignore="true" data-bwignore data-form-type="other" spellcheck="false" autocapitalize="off" value="${esc(paste)}" />
            <button type="button" class="mb-btn primary" data-act="add" ${s.busy ? "disabled" : ""}>${esc(t("addBtn"))}</button></form>
          ${target ? `<div class="cp-sub kx-line" role="status">${esc(t("forAsk", { label: target.text }))}</div>` : ""}
          ${msgNote ? `<div class="kx-msg ${msgNote.ok ? "ok" : "bad"}" role="status">${msgNote.ok ? CHECK : ""}<span>${esc(msgNote.text)}</span></div>` : s.status ? `<div class="cp-status kx-status" role="status">${esc(s.status)}</div>` : ""}
          ${held ? whichBox() : ""}
          <div class="cp-sub kx-line">${esc(t("keysNote"))} <a href="${HELP}" target="_blank" rel="noopener noreferrer">${esc(t("learnMore"))}</a></div>
          ${asked.length ? `${lab(t("asksHead"))}<div class="d-card cp-card">${asked.map(row).join("")}</div>` : ""}
          ${lab(t("inProject"))}
          <div class="d-card cp-card">${rest.length ? rest.map(row).join("") : `<div class="cp-pad cp-none"><b>${esc(t("noKeys"))}</b></div>`}</div>
          <div class="d-card cp-card kx-advcard"><button type="button" class="cp-row cp-pick kx-fold" data-act="adv" aria-expanded="${adv}"><span class="kx-ico" aria-hidden="true">${ICO("gear")}</span><span class="cp-grow"><span class="cp-t">${esc(t("sec_adv"))}</span></span><span class="kx-chev${adv ? " open" : ""}" aria-hidden="true">${ICO("chev", 18)}</span></button>
          ${adv ? `${advRows()}${cmdRows()}
            <div class="cp-form kx-addname"><div class="cp-sublab nopad">${esc(t("addByName"))}</div>
              <div class="cp-seg two" role="radiogroup" aria-label="${esc(t("addByName"))}">${[["key", "kindKey"], ["var", "kindSetting"]].map(([k, w]) => `<button type="button" role="radio" aria-checked="${nKind === k}" class="cp-opt${nKind === k ? " on" : ""}" data-act="kind" data-k="${k}">${esc(t(w))}</button>`).join("")}</div>
              <div class="kx-two"><input class="mb-input" id="kx-name" autocomplete="off" autocapitalize="characters" spellcheck="false" placeholder="${esc(t(nKind === "var" ? "varNamePh" : "nameUp"))}" aria-label="${esc(t("keyName"))}" value="${esc(nName)}" />
              <input class="mb-input" id="kx-val" ${nKind === "key" ? 'type="password" autocomplete="new-password"' : 'type="text" autocomplete="off"'} spellcheck="false" placeholder="${esc(t("valuePh"))}" aria-label="${esc(t("keyValue"))}" value="${esc(nValue)}" /></div>
              <button type="button" class="mb-btn" data-act="name-add" ${s.busy ? "disabled" : ""}>${esc(t("addBtn"))}</button></div>` : ""}</div>`;
        },
        input(x) {
          if (x.id === "kx-key") paste = x.value;
          else if (x.id === "kx-svc") heldService = x.value;
          else if (x.id === "kx-name") nName = x.value.toUpperCase();
          else if (x.id === "kx-val") nValue = x.value;
          else if (x.classList && x.classList.contains("cp-scope")) { const k = x.value; if (SCOPES.some(([c]) => c === k)) putScope(x.dataset.kind, x.dataset.n, k); }
        },
        key(e) { if (e.key !== "Enter") return; if (e.target.id === "kx-key") { e.preventDefault(); s.root.querySelector('[data-act="add"]').click(); } else if (e.target.id === "kx-svc") { e.preventDefault(); s.root.querySelector('[data-act="svc-add"]').click(); } else if (e.target.id === "kx-name" || e.target.id === "kx-val") { e.preventDefault(); s.root.querySelector('[data-act="name-add"]').click(); } },
        click(a, b) {
          const env = s.data.env;
          if (a === "apps") return openApps();
          if (a === "paste-to") {
            // The ask is remembered, so the key is saved under the ask's own name and the ask closes.
            forId = b.dataset.ask || ""; s.draw();
            const k = s.root.querySelector("#kx-key"); if (k) { k.focus(); k.scrollIntoView({ block: "center", behavior: "smooth" }); } return;
          }
          if (a === "drop-ask") { const id = b.dataset.ask; if (forId === id) forId = ""; return s.act(async () => { await MB.api("DELETE", `${base(project)}/keys/asks/${encodeURIComponent(id)}`); s.data = await loadKeys(project); changed(); }, t("removed")); }
          if (a === "cmd-rm") { const id = b.dataset.id; return s.act(async () => { await MB.api("DELETE", `${base(project)}/team/commands/${encodeURIComponent(id)}`); s.data = await loadKeys(project); changed(); }, t("removed")); }
          if (a === "adv") { adv = !adv; return s.draw(); }
          if (a === "rm") { ask = b.dataset.n; return s.draw(); }
          if (a === "rm-no") { ask = ""; return s.draw(); }
          if (a === "rm-yes") {
            const n = b.dataset.n, kind = b.dataset.kind; ask = "";
            return s.act(async () => { if (kind === "var") { const vars = env.vars.filter((v) => v.name !== n); await MB.api("PATCH", base(project) + "/settings", { environment: { vars } }); env.vars = vars; } else { await MB.api("DELETE", `${base(project)}/secrets/${encodeURIComponent(n)}`); s.data = await loadKeys(project); } changed(); }, t("removed"));
          }
          if (a === "add") {
            const key = paste.trim(); if (!key) { const k = s.root.querySelector("#kx-key"); if (k) k.focus(); return; }
            msgNote = null; paste = ""; held = ""; heldChoices = []; heldService = "";
            const target = forId && keyRows(s.data.asks).find((r) => r.ask && r.ask_id === forId); forId = "";
            if (target) return s.act(() => saveKey(key, target.name, target.service_name ? { service: target.service_name } : {}));
            return s.act(async () => {
              const d = await MB.api("POST", base(project) + "/keys/detect", { key });
              // The app could not tell: keep the key in memory only (never drawn) and ask which service it is for.
              if (d && d.unknown) { held = key; heldChoices = Array.isArray(d.choices) ? d.choices : []; return; }
              await saveKey(key, d.name, {});
            });
          }
          if (a === "pick") { const c = heldChoices[+b.dataset.i], key = held; if (!c || !key) return; held = ""; heldChoices = []; return s.act(() => saveKey(key, c.name, c.service_name ? { service: c.service_name } : {})); }
          if (a === "svc-no") { held = ""; heldChoices = []; heldService = ""; return s.draw(); }
          if (a === "svc-add") {
            const svc = heldService.trim(), key = held; if (!svc) { const k = s.root.querySelector("#kx-svc"); if (k) k.focus(); return; }
            return s.act(async () => {
              const d = await MB.api("POST", base(project) + "/keys/detect", { key, service: svc });
              await saveKey(key, d.name, { service: svc });
              held = ""; heldChoices = []; heldService = "";
            });
          }
          if (a === "kind") { nKind = b.dataset.k === "var" ? "var" : "key"; return s.draw(); }
          if (a === "name-add") {
            if (!VAR.test(nName)) { s.error = t(nKind === "var" ? "errVarName" : "errSecName"); return s.draw(); }
            if (!nValue) { s.error = t("errValue"); return s.draw(); }
            const n = nName, v = nValue; nName = ""; nValue = "";
            // A plain setting is saved with the project's settings (it is shown); a key goes to the sealed store (it never comes back).
            if (nKind === "var") {
              if (env.vars.length >= 50 && !env.vars.some((x) => x.name === n)) { s.error = t("errVars"); return s.draw(); }
              const vars = [...env.vars.filter((x) => x.name !== n), { name: n, value: v, scope: "both" }];
              return s.act(async () => { await MB.api("PATCH", base(project) + "/settings", { environment: { vars } }); env.vars = vars; changed(); }, t("saved"));
            }
            return s.act(async () => { await MB.api("PUT", `${base(project)}/secrets/${encodeURIComponent(n)}`, { value: v, scope: "both" }); s.data = await loadKeys(project); changed(); }, t("saved"));
          }
        },
      };
    });
  }

  // =============================================================== Network access (inside Advanced)
  function network(el, project, o) {
    return part(el, project, o, (s) => {
      let site = "";
      const sub = (x) => `<div class="cp-sub">${x}</div>`;
      const patch = (env) => s.act(async () => { const r = await MB.api("PATCH", base(project) + "/settings", { environment: env }); Object.assign(s.data.environment, r && r.environment ? r.environment : env); }, t("saved"));
      return {
        load: async () => { const d = await MB.api("GET", base(project) + "/settings"); const e = d.environment || {}; return { environment: { network: e.network || "full", allow: e.allow || [] } }; },
        render() {
          const e = s.data.environment, net = e.network || "full", allow = e.allow || [];
          const netSeg = `<div class="cp-seg" role="radiogroup" aria-label="${esc(t("netAccess"))}">${NETS.map(([k, w]) => `<button type="button" role="radio" aria-checked="${net === k}" class="cp-opt${net === k ? " on" : ""}" data-act="net" data-k="${k}">${esc(t(w))}</button>`).join("")}</div>`;
          const sites = allow.map((h) => `<span class="cp-chip"><span class="cp-code">${esc(h)}</span><button type="button" class="cp-x" data-act="site-rm" data-n="${esc(h)}" aria-label="${esc(t("removeName", { name: h }))}">${X}</button></span>`).join("");
          const limited = net === "limited" ? `<div class="cp-form"><div class="cp-sublab nopad">${esc(t("sitesReach"))}</div>${sites ? `<div class="cp-chips">${sites}</div>` : sub(esc(t("noSites")))}
            <input class="mb-input" id="cp-site" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="example.com" aria-label="${esc(t("siteAllow"))}" value="${esc(site)}" />
            <button type="button" class="mb-btn" data-act="site-add" ${s.busy ? "disabled" : ""}>${esc(t("allowSite"))}</button></div>` : "";
          return `${head(t("netAccess"), s.opts)}${note(s.error)}${s.status ? `<div class="cp-status" role="status">${esc(s.status)}</div>` : ""}
          <div class="d-card cp-card">${netSeg}<div class="cp-pad">${sub(esc(t(`netW_${["none", "limited", "full"].includes(net) ? net : "full"}`)))}</div>${limited}</div>
          ${sub(esc(t("termEnforced")))}`;
        },
        input(x) { if (x.id === "cp-site") site = x.value; },
        key(e) { if (e.key === "Enter" && e.target.id === "cp-site") { e.preventDefault(); s.root.querySelector('[data-act="site-add"]').click(); } },
        click(a, b) {
          const e = s.data.environment;
          if (a === "net") { if (!NETS.some(([x]) => x === b.dataset.k)) return; return patch({ network: b.dataset.k }); }
          if (a === "site-rm") return patch({ allow: (e.allow || []).filter((h) => h !== b.dataset.n) });
          if (a === "site-add") {
            const h = site.trim().toLowerCase().replace(/^[a-z]+:\/\//, "").replace(/[/:?#].*$/, "").replace(/\.$/, "");
            if (!/^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$/.test(h) || !h.includes(".")) { s.error = t("errSite"); return s.draw(); }
            if ((e.allow || []).length >= 100 && !(e.allow || []).includes(h)) { s.error = t("errSites"); return s.draw(); }
            site = ""; return patch({ allow: [...(e.allow || []).filter((x) => x !== h), h] });
          }
        },
      };
    });
  }

  // =============================================================== Spending (what was spent; Max mode, with its own cap, sits under it in Settings)
  function spend(el, project, o) {
    return part(el, project, o, (s) => {
      const row = (icon, label, fig) => `<div class="cp-row"><span class="kx-ico" aria-hidden="true">${ICO(icon)}</span><div class="cp-grow"><div class="cp-t">${esc(label)}</div></div><div class="cp-fig">${fig}</div></div>`;
      return {
        load: () => MB.api("GET", base(project) + "/usage"),
        render() {
          const d = s.data, by = d.by_bot || [];
          return `<div class="d-card cp-card">${row("sun", t("today"), money(d.today))}${row("clock", t("allTime"), money(d.total))}</div>
          ${lab(t("byBot"))}
          <div class="d-card cp-card">${by.length ? by.map((b) => `<div class="cp-row"><div class="cp-grow"><div class="cp-t">${esc(b.name)}</div></div><div class="cp-fig">${money(b.spent)}</div></div>`).join("") : `<div class="cp-pad cp-none"><b>${esc(t("noSpend"))}</b><div class="cp-sub">${esc(t("noSpendSub"))}</div></div>`}</div>`;
        },
      };
    });
  }

  // =============================================================== Ready to build? (the Setup tab: a short checklist, every row from real data)
  // Team: the project's team is confirmed (the same answer that hides "Looks good"). Keys and apps: how many asks are still open (GET keys).
  // What the team knows: a check once there is a note or a file, else a quiet "Optional". Code home: the project has a GitHub repo.
  // Where it goes live: a host (Vercel) is connected (GET deploy, host_connected).
  const READY = [["team", "rd_team", "people"], ["keys", "sec_keys", "key"], ["know", "sec_know", "book"], ["code", "rd_code", "code"], ["live", "rd_live", "rocket"]];
  const hasKnow = (items, st) => (Array.isArray(items) ? items : []).length > 0 || !!(st && st.memory && String(st.memory.notes || "").trim());
  async function readySummary(project) {
    const one = (p) => p.then((v) => v, () => null);
    const [p, k, c, st, d] = await Promise.all([one(MB.api("GET", base(project))), one(loadKeys(project)), one(MB.api("GET", base(project) + "/context")), one(MB.api("GET", base(project) + "/settings")), one(MB.api("GET", base(project) + "/deploy"))]);
    const app = (id) => !!k && (k.asks || []).some((a) => a.kind === "app" && a.id === id && a.connected === true);
    return {
      team: !!p && p.confirmed === true,
      keys: k ? needCount(k) : 0, keysKnown: !!k,
      know: hasKnow(c && (Array.isArray(c) ? c : c.items), st),
      code: !!p && !!p.repo, github: app("github"),
      live: !!d && d.host_connected === true,
    };
  }
  function ready(el, project, o) {
    return part(el, project, o, (s) => ({
      load: () => readySummary(project),
      render() {
        const d = s.data;
        const row = ([id, w, icon]) => {
          const n = id === "keys" ? d.keys : 0, okay = id === "keys" ? n === 0 : !!d[id];
          // A row that needs something says what (a count, or "Set up") in the signal colour. "What the team knows" is optional: a quiet word, never a warning.
          const word = id === "keys" ? needWord(n) : id === "know" ? t("rd_optional") : t("rd_set");
          const state = okay ? t("stReady") : id === "know" ? t("rd_optional") : word;
          const right = okay ? `<span class="kx-check" title="${esc(t("stReady"))}" aria-hidden="true">${CHECK}</span>` : id === "know" ? `<span class="kx-quiet">${esc(word)}</span>` : `<span class="kx-st need">${esc(word)}</span>`;
          return `<button type="button" class="cp-row cp-pick kx-ready" data-act="go" data-id="${id}" aria-label="${esc(t(w))}, ${esc(state)}"><span class="kx-ico" aria-hidden="true">${ICO(icon)}</span><span class="cp-grow"><span class="cp-t">${esc(t(w))}</span></span>${right}<span class="kx-chev" aria-hidden="true">${ICO("chev", 18)}</span></button>`;
        };
        return `${head(t("rd_title"), s.opts)}<div class="d-card cp-card">${READY.map(row).join("")}</div>`;
      },
      click(a, b) { if (a === "go" && s.opts.go) s.opts.go(b.dataset.id, { github: !!(s.data && s.data.github) }); },
    }));
  }

  // =============================================================== Settings (five sections: Basics, Keys and apps, What the team knows, Spending, Advanced)
  const SECS = [["basics", "sec_basics", "sliders"], ["keys", "sec_keys", "key"], ["know", "sec_know", "book"], ["spend", "sec_spend", "coin"], ["adv", "sec_adv", "gear"]];
  const phone = () => matchMedia("(max-width: 760px)").matches;
  // Returns { back(): true when it handled the page's back arrow (a phone, inside a section: back to the list) }. opts.onView(view) tells the page which arrow to draw.
  function settings(el, project, o) {
    o = o || {};
    const root = document.createElement("div");
    root.className = "cp cp-set sx";
    el.replaceChildren(root);
    let sec = SECS.some(([k]) => k === o.section) ? o.section : "basics", view = o.section ? "sec" : "list";
    let gen = null, mem = null, err = "", status = "", loadErr = "", busy = false, g = null, m = null, sum = null;
    const sub = (x) => `<div class="cp-sub">${x}</div>`;
    const body = () => root.querySelector(".sx-body");
    const word = (k) => t(SECS.find(([x]) => x === k)[1]);
    const told = () => { if (typeof o.onView === "function") o.onView(view === "sec" && phone() ? "sec" : "list"); };

    // The short status on the right of each section, from real data: "1 needed" in the signal colour, a check when nothing is open, a figure.
    function stat(k) {
      if (!sum) return "";
      if (k === "keys") return sum.needs ? `<span class="sx-st need"><span class="sx-full">${esc(needWord(sum.needs))}</span><span class="sx-short">${sum.needs}</span></span>` : sum.keysKnown ? `<span class="sx-st ok" title="${esc(t("stReady"))}" aria-label="${esc(t("stReady"))}" role="img">${CHECK}</span>` : "";
      if (k === "know") return sum.know ? `<span class="sx-st ok" title="${esc(t("stReady"))}" aria-label="${esc(t("stReady"))}" role="img">${CHECK}</span>` : "";
      if (k === "spend" && sum.today != null) return `<span class="sx-st txt"><span class="sx-full">${esc(money(sum.today))}</span></span>`;
      return "";
    }
    function paintNav() {
      const nav = root.querySelector(".sx-nav"); if (!nav) return;
      nav.innerHTML = SECS.map(([k, w, icon]) => `<button type="button" role="tab" class="sx-item${k === sec ? " on" : ""}${k === "adv" ? " last" : ""}" data-sec="${k}" aria-selected="${k === sec}" tabindex="${k === sec ? 0 : -1}"><span class="kx-ico" aria-hidden="true">${ICO(icon)}</span><span class="sx-w">${esc(t(w))}</span>${stat(k)}<span class="sx-go" aria-hidden="true">${ICO("chev", 18)}</span></button>`).join("");
    }
    function shell() {
      root.dataset.view = view;
      root.innerHTML = `<nav class="sx-nav d-card cp-card" role="tablist" aria-orientation="vertical" aria-label="${esc(t("projSettings"))}"></nav>
        <section class="sx-main"><header class="sx-bar"><h2 class="sx-title">${esc(word(sec))}</h2></header><div class="sx-body" role="tabpanel"></div></section>`;
      paintNav(); show(); told();
    }
    async function loadSummary() {
      try {
        const [k, u, c, st] = await Promise.all([loadKeys(project), MB.api("GET", base(project) + "/usage").catch(() => null), MB.api("GET", base(project) + "/context").catch(() => null), MB.api("GET", base(project) + "/settings").catch(() => null)]);
        sum = { needs: needCount(k), keysKnown: true, today: u ? u.today : null, know: hasKnow(c && (Array.isArray(c) ? c : c.items), st) };
      } catch { sum = null; }
      paintNav();
    }
    async function loadSettings() {
      loadErr = "";
      try { const d = await MB.api("GET", base(project) + "/settings"); gen = Object.assign({ name: project.name || "", description: "", color: project.color || COLORS[0][0] }, d.general); mem = Object.assign({ notes: "", use_my_memory: true }, d.memory); g = { ...gen }; m = { ...mem }; }
      catch (e) { loadErr = fail(e); }
    }

    function show() {
      const b = body(); if (!b) return;
      const ttl = root.querySelector(".sx-title"); if (ttl) ttl.textContent = word(sec);
      const emb = { embedded: true, nohead: true };
      if (sec === "keys") return void keysApps(b, project, { ...emb, onChange: loadSummary });
      if (sec === "spend") { b.innerHTML = `<div class="cp-sec first"></div><div class="cp-sec"></div>`; spend(b.children[0], project, emb); max(b.children[1], project, { embedded: true, labhead: true }); return; }
      if (sec === "adv") { b.innerHTML = `<div class="cp-sec first"></div><div class="cp-sec"></div>`; runsOn(b.children[0], project, { embedded: true, labhead: true }); network(b.children[1], project, { embedded: true, labhead: true }); return; }
      if (loadErr) { b.innerHTML = problem(loadErr); return; }
      if (!gen) { b.innerHTML = wait(); return; }
      if (sec === "basics") {
        const dirty = g.name !== gen.name || g.description !== gen.description || g.color !== gen.color;
        const sw_ = COLORS.concat(COLORS.some(([c]) => c === g.color) ? [] : [[g.color, "current"]]).map(([c, n]) => `<button type="button" role="radio" aria-checked="${g.color === c}" aria-label="${esc(t(n === "current" ? "current" : `c_${n}`))}" title="${esc(t(n === "current" ? "current" : `c_${n}`))}" class="cp-dot${g.color === c ? " on" : ""}" data-act="color" data-c="${c}"><i style="background:${c}"></i></button>`).join("");
        b.innerHTML = `${note(err)}${status ? `<div class="cp-status" role="status">${esc(status)}</div>` : ""}
          ${lab(t("name"))}<div class="cp-field"><input class="mb-input" id="cp-name" autocomplete="off" maxlength="80" aria-label="${esc(t("projName"))}" value="${esc(g.name)}" /></div>
          ${lab(t("forWhat"))}<div class="cp-field"><textarea class="mb-input" id="cp-desc" rows="3" maxlength="500" aria-label="${esc(t("forWhatAria"))}">${esc(g.description)}</textarea></div>
          ${lab(t("colour"))}<div class="cp-dots" role="radiogroup" aria-label="${esc(t("colour"))}">${sw_}</div>
          <div class="cp-btns"><button type="button" class="mb-btn primary" data-act="save-gen" ${dirty && !busy && g.name.trim() ? "" : "disabled"}>${esc(t("saveChanges"))}</button></div>`;
      } else {
        const dirty = m.notes !== mem.notes || !!m.use_my_memory !== !!mem.use_my_memory;
        b.innerHTML = `${note(err)}${status ? `<div class="cp-status" role="status">${esc(status)}</div>` : ""}
          <div class="cp-sub kx-line">${esc(t("knowLine"))}</div>
          ${lab(t("notesTeam"))}<div class="cp-field"><textarea class="mb-input" id="cp-notes" rows="4" aria-label="${esc(t("notesTeam"))}" placeholder="${esc(t("notesPh"))}">${esc(m.notes)}</textarea></div>
          <div class="d-card cp-card"><div class="cp-row" title="${esc(t("memTip"))}"><span class="kx-ico" aria-hidden="true">${ICO("brain")}</span><div class="cp-grow"><div class="cp-t">${esc(t("useMem"))}</div></div>${sw(m.use_my_memory, "mem", t("useMem"))}</div></div>
          <div class="cp-btns"><button type="button" class="mb-btn primary" data-act="save-mem" ${dirty && !busy ? "" : "disabled"}>${esc(t("saveChanges"))}</button></div>
          <div class="cp-sec"></div>`;
        context(b.querySelector(".cp-sec"), project, { embedded: true, nohead: true, onChange: loadSummary });
      }
    }

    const run = async (fn, ok, done) => {
      if (busy) return; busy = true; err = ""; status = ""; show();
      try { await fn(); status = ok; if (done) done(); } catch (e) { err = fail(e); }
      busy = false; show();
    };
    const openSec = (k) => { sec = k; view = "sec"; err = ""; status = ""; root.dataset.view = view; paintNav(); show(); told(); };

    root.addEventListener("click", (e) => {
      const it = e.target.closest(".sx-item");
      if (it) { openSec(it.dataset.sec); const n = root.querySelector(".sx-item.on"); if (n && !phone()) n.focus({ preventScroll: true }); return; }
      const a = e.target.closest("[data-act]");
      if (!a || a.disabled || !body().contains(a) || a.closest(".cp .cp")) return;
      if (a.dataset.act === "retry" && (sec === "basics" || sec === "know")) { gen = null; show(); return loadSettings().then(show); }
      if (a.dataset.act === "color") { g.color = a.dataset.c; status = ""; return show(); }
      if (a.dataset.act === "mem") { m.use_my_memory = !m.use_my_memory; status = ""; return show(); }
      if (a.dataset.act === "save-gen") return run(async () => { await MB.api("PATCH", base(project) + "/settings", { general: { name: g.name.trim(), description: g.description, color: g.color } }); g.name = g.name.trim(); gen = { ...g }; project.name = gen.name; project.color = gen.color; window.dispatchEvent(new CustomEvent("vc:project-changed", { detail: { id: project.id } })); }, t("saved"));
      if (a.dataset.act === "save-mem") return run(async () => { await MB.api("PATCH", base(project) + "/settings", { memory: { notes: m.notes, use_my_memory: !!m.use_my_memory } }); mem = { ...m }; loadSummary(); }, t("saved"));
    });
    root.addEventListener("input", (e) => {
      const x = e.target;
      if (x.id === "cp-name") g.name = x.value; else if (x.id === "cp-desc") g.description = x.value; else if (x.id === "cp-notes") m.notes = x.value; else return;
      const btn = body().querySelector('[data-act="save-gen"], [data-act="save-mem"]'); if (!btn) return;
      btn.disabled = busy || (sec === "basics" ? !(g.name.trim() && (g.name !== gen.name || g.description !== gen.description || g.color !== gen.color)) : m.notes === mem.notes && !!m.use_my_memory === !!mem.use_my_memory);
    });
    root.addEventListener("keydown", (e) => {
      const x = e.target.closest(".sx-item");
      if (!x || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
      const i = SECS.findIndex(([k]) => k === sec), n = SECS[(i + (e.key === "ArrowDown" ? 1 : SECS.length - 1)) % SECS.length][0];
      e.preventDefault(); sec = n; paintNav(); show(); root.querySelector(".sx-item.on").focus();
    });

    shell();
    loadSummary();
    loadSettings().then(show);
    return {
      // On a phone, inside a section, the page's arrow goes back to the list of sections; anywhere else it is the page's own (back to the project).
      back() { if (view !== "sec" || !phone()) return false; view = "list"; root.dataset.view = view; paintNav(); told(); const n = root.querySelector(".sx-item.on"); if (n) n.focus({ preventScroll: true }); return true; },
    };
  }

  MB.codeParts = { settings, deploy: (el, p, o) => void deploy(el, p, o), needsApps: (el, p) => void needsApps(el, p), runsOn: (el, p) => void runsOn(el, p), context: (el, p) => void context(el, p), max: (el, p, o) => void max(el, p, o), network: (el, p, o) => void network(el, p, o), keysApps: (el, p, o) => void keysApps(el, p, o), spend: (el, p, o) => void spend(el, p, o), ready: (el, p, o) => void ready(el, p, o) };
})();
