// MegaBots feature: Apps (Gmail, Calendar, Drive, Notion and the other apps the Bots can use).
// Apps grouped by job. Your added apps sit on top as rows; the rest are small tiles under plain job headings,
// each saying how much setup it takes. A tile opens the app's sheet: services, which Bots may use it and how far,
// sign-in, setup and remove. "Add another app" takes any https address. Keys stay on the server, encrypted;
// this page never sees them. Every user-visible string is in T below (English and Mexican Spanish).
(() => {
  const esc = (x) => MB.esc(x);
  const enc = encodeURIComponent;

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es". Callers escape any vars they pass in. ----
  const T = {
    en: {
      code_free_mail_limit: "Free includes one email and one calendar. Remove the one you have first, or switch to Pro to connect more.",
      wrong: "Something went wrong. Try again.",
      off: "Off", read: "Read", draft: "Draft", change: "Change",
      access: "Access",
      levelHelp: "Read: look things up. Draft: also write drafts you send yourself. Change: also send, create and delete; each change still asks you first, until you tell a Bot to stop asking.",
      // job groups
      g_mail: "Email, calendar and files", g_talk: "Talk to your team", g_notes: "Notes and docs", g_money: "Get paid", g_plan: "Plan the work",
      g_make: "Make content", g_customers: "Customers", g_research: "Research", g_build: "Build and ship", g_numbers: "Know your numbers",
      g_other: "More apps", g_mine: "Added by you", g_own: "Add your own", g_soon: "Coming next",
      // effort lines (keep each under about 14 characters)
      effGh: "Sign in", effTap: "One tap", effKey: "Paste a key", effSetup: "{n} min", effMin: "{n} min", effGuided: "Guided setup",
      builder: "Builder", pro: "Pro", notReviewed: "Not reviewed",
      comingNext: "Coming next: {names}", tellMeWhen: "Tell me when it's ready:", readyToAdd: "{name} is ready to add", tellMe: "Tell me when", noted: "Noted", soonLabel: "Tell me when {name} is ready",
      // lists and tiles
      yourApps: "Your apps", addAnApp: "Add an app", searchApps: "Search apps",
      notHere: "Not here?", addByAddr: "Add it by address.",
      addAnother: "Add another app", addAnotherSub: "Any address", newTag: "New", newLine: "New. We have not signed in to this one ourselves yet. If it does not connect, tell your Bot.", proLock: "Adding your own apps is part of Pro.",
      connected: "Connected", needsSetup: "Needs setup", on: "On", signAgain: "Sign in again", reconnectChange: "Reconnect to let Bots archive, label and trash", notSignedIn: "Not signed in", noKeyYet: "No key", paused: "Paused",
      noBots: "No Bots can use it",
      mayRead: "read", mayDraft: "read and draft", mayChange: "read, draft and change", mayOne: "{bot} may {what}",
      loading: "Loading...", didntLoad: "That didn't load",
      noKey: "Apps can't be connected yet. {bot} can set it up for you.", askSetupBtn: "Ask {bot} to set it up",
      askMsgAll: "Please help me set up the app connections (Apps window)",
      // sheet
      close: "Close", sheetAny: "Any app that gives you an address to connect to", addGoogle: "Add a Google account", anotherGoogle: "Another Google account",
      whoCan: "Who can use it", whichBots: "Which Bots may use it?", whichHint: "Your lead Bot starts at Read and draft. The other Bots are off. Change any of it here.", whichHintRead: "Your lead Bot starts at Read only. The other Bots are off. Change any of it here.",
      done: "Done", newBots: "New Bots",
      services: "Services", add: "Add", remove: "Remove", removeX: "Remove {name}", svcConn: ", connected", svcNot: ", not signed in",
      phId: "PostHog id number", phWhere: "Where is it", phUs: "US (us.posthog.com)", phEu: "Europe (eu.posthog.com)", phHost: "PostHog host", keyH: "Key", keySet: "Set", keyPlaceholder: "Paste the key", keyFor: "Key for {name}", save: "Save", changeBtn: "Change",
      saveKey: "Save key",
      whichAccount: "Which account", labelPh: "Work, Personal...", labelFor: "Label for the other account", labelIn: "Label: Work, Personal...",
      connect: "Connect", connectX: "Connect {name}", signIn: "Sign in", signOut: "Sign out", anotherAcct: "Add another account", optsShow: "Show account options",
      removeSure: "Remove <strong>{name}</strong>? Bots lose access, and you'd sign in again to add it back.", cancel: "Cancel",
      pickOne: "Pick at least one service.",
      toast_signedOut: "Signed out", toast_removed: "Removed", toast_added: "Added", toast_addedSign: "Added. Sign in to connect it.", toast_addedSvc: "Added. Sign in again to use it.",
      toast_keySaved: "Key saved", toast_appKeySaved: "{app} app key saved", toast_saved: "Saved", toast_allowed: "Allowed",
      // guided setup (Google, Slack, Microsoft, HubSpot)
      guideText: "Sign in to {app} on your VectoBots computer, then let your Bot do the rest.",
      guideBtn: "Ask {bot} to set it up", guideNoBot: "Add a Bot first, then it can set this up for you.",
      askMsgApp: "Please set up {app} for me. I will sign in myself on the VectoBots computer.",
      byHand: "Do it by hand", appKey: "{app} app key", oneTime: "One-time setup",
      clientId: "Client ID", clientSecret: "Client secret", savedPaste: "Saved. Paste to replace.", howGet: "How to get it",
      stepsGoogle: `<ol class="ap-steps">
      <li>In <a href="https://console.cloud.google.com/projectcreate" target="_blank" rel="noopener">Google Cloud</a>, create a project called {product}. Join the <a href="https://developers.google.com/workspace/preview" target="_blank" rel="noopener">Workspace Developer Preview</a> with the same account.</li>
      <li>Turn on the <a href="https://console.cloud.google.com/flows/enableapi?apiid=gmail.googleapis.com,drive.googleapis.com,docs.googleapis.com,sheets.googleapis.com,slides.googleapis.com,calendar-json.googleapis.com,people.googleapis.com" target="_blank" rel="noopener">Google APIs</a> and their <a href="https://console.cloud.google.com/flows/enableapi?apiid=gmailmcp.googleapis.com,drivemcp.googleapis.com,docsmcp.googleapis.com,sheetsmcp.googleapis.com,slidesmcp.googleapis.com,calendarmcp.googleapis.com" target="_blank" rel="noopener">MCP services</a>.</li>
      <li>Google Auth Platform: <b>Internal</b> for a Workspace that signs in only its own people; otherwise <b>External</b>, then <b>Publish app</b> (never leave it in Testing: sign-ins stop after 7 days). Add the Gmail, Calendar, Drive, Docs, Sheets and Slides scopes under Data Access.</li>
      <li>Clients: a <b>Web application</b> client with this redirect address: <code class="ap-code">{redirect}</code> and <b>Use this client for an AI-powered agent</b> ticked.</li>
      <li>Add a secret, then copy the client ID and the secret here.</li></ol>`,
      stepsSlack: `<ol class="ap-steps">
      <li>Open your {product} app at <a href="https://api.slack.com/apps" target="_blank" rel="noopener">api.slack.com/apps</a>, or create one from <code class="ap-code">deploy/slack-app-manifest.yaml</code>.</li>
      <li>OAuth &amp; Permissions: add the redirect address <code class="ap-code">{redirect}</code> and the user scopes in that manifest.</li>
      <li>Basic Information: copy the client ID and client secret here.</li></ol>`,
      stepsOther: `<ol class="ap-steps"><li>Make an app on the service's developer page with this redirect address: <code class="ap-code">{redirect}</code>.</li><li>Copy its client ID and secret here.</li></ol>`,
      // add another app
      addrLabel: "Address", addrPh: "https://", nameLabel: "Name", namePh: "Filled in from the address",
      addSign: "Add and sign in", whoMay: "Who may use it?", whoNote: "Read only. Every other Bot is off.",
      advanced: "Advanced", signHow: "Sign in", signAuto: "Find it for me", signOauth: "Sign in with the app", signKey: "Paste a key", signNone: "No sign-in",
      advHelp: "Pick another way to sign in only if the automatic one fails.",
      fine: "Not reviewed by VectoBots. Anything it can change asks you first.",
      httpsOnly: "Only https addresses.", checking: "Checking the address...",
      pausedBanner: "Paused: its tools changed.", reviewAllow: "Allow again",
      // vault tab
      vaultLead: "Your passwords, kept encrypted.", vaultPasswords: "Passwords", vaultSub: "Add, import and search your passwords. Bots never see them.", openVault: "Open Vault", vaultSummary: "Your passwords", vaultTitle: "Vault",
      // settings summary
      sumStart: "Gmail, Calendar, Drive, Slack and more", sumNone: "None yet. Add Google, Notion or Slack", sumOn: "{on} connected", sumWait: ", {off} waiting for you",
      words: "accounts connected plugins connect apps gmail email calendar drive docs sheets slides slack notion github google vercel canva supabase linear asana stripe mcp access stdio local n8n make zapier bridges",
      appsTitle: "Apps",
      doorAll: "All", door1: "Official & Local MCP", door2: "AI Plan Apps", door3: "Bridges (n8n / Make)", doorTabsAria: "Connector doors",
      door2Title: "Apps from your AI subscription", door2Sub: "Connect apps inside Antigravity (agy), Claude, or ChatGPT, then choose which Bots can read or ask to act.",
      door2Empty: "Switch a Bot to Antigravity, Claude, or ChatGPT plan to inherit apps from your subscription.",
      door3Title: "Automation Bridges (n8n / Make / Zapier)", door3Sub: "Connect external workflows to your Bots. Risky steps pause on Today so you can approve or deny from your phone.",
      bridgeName: "Bridge name", bridgeNamePh: "e.g. Client onboarding approval", bridgePlatform: "Platform", bridgeBot: "Assigned Bot", bridgeCustom: "Custom Webhook",
      bridgeAllow: "Allowed callback domains (optional)", bridgeAllowPh: "hooks.n8n.cloud, hook.us1.make.com",
      bridgeReqApp: "Always pause on my phone for approval", bridgeCreate: "Create bridge", bridgeSaving: "Creating...",
      bridgeCreated: "Bridge ready — copy its secret now (shown once)", bridgeEndpoint: "Webhook endpoint", bridgeSecretLabel: "Signing secret",
      bridgeCopy: "Copy", bridgeCopied: "Copied", bridgePause: "Pause", bridgeResume: "Resume", bridgeDelete: "Delete",
      bridgePaused: "Paused", bridgeActive: "Active", bridgeNone: "No workflow bridges yet. Create one above to connect n8n, Make, or Zapier.",
      bridgeNeedName: "Enter a bridge name.", bridgeNeedBot: "Pick a Bot first.",
      runsTitle: "Recent bridge runs", runsNone: "No bridge runs yet.", runsOpenToday: "Review in Today",
      dec_approved: "Approved", dec_denied: "Denied", dec_expired: "Expired", dec_closed: "Closed",
      status_awaiting_approval: "Waiting for your OK", status_completed: "Completed", status_denied: "Denied", status_approved: "Sending callback", status_callback_failed: "Callback failed",
      startersTitle: "Starter templates", startersSub: "Ready-to-import workflows with placeholders — no secrets baked in.",
      starterCopy: "Copy JSON", starterDownload: "Download JSON",
      bpTitle: "Portable Bot Blueprints", bpSub: "Export a Bot role, rules, and routines without keys, chats, or private memories. Imported routines always start paused.",
      bpChooseBot: "Bot to export", bpExportJson: "Export JSON", bpExportMd: "Export Markdown",
      bpImportLabel: "Import a Blueprint JSON", bpImportPh: "Paste a vectobots-blueprint v2 JSON here...",
      bpImportBtn: "Import Blueprint", bpImporting: "Importing...", bpImportEmpty: "Paste a blueprint JSON first.",
      bpImported: "Created \"{name}\" with {n} paused routines.", bpLoading: "Loading bridges...",
      stdioTile: "Local Stdio MCP", stdioSub: "Run locally on server", stdioSheetSub: "Starts directly inside botd with sealed keys and approvals.",
      stdioPresets: "Starter templates", stdioCmd: "Command", stdioArgs: "Arguments", stdioEnv: "Environment secrets (optional)",
      stdioAddEnv: "+ Add variable", stdioEnvKey: "VAR_NAME", stdioEnvVal: "Secret value",
      stdioNoKey: "Environment secrets need a plugins key on the server. Leave blank if not needed.",
      stdioTest: "Test handshake", stdioTesting: "Testing handshake...", stdioOk: "{n} tools discovered",
      stdioFail: "Handshake failed: {err}", stdioLocalHost: "Local MCP (stdio)", stdioModeHttps: "Remote HTTPS", stdioModeLocal: "Local Stdio",
      stdioNeedCmd: "Pick a valid command (npx, uvx, node, python3, python, docker).",
    },
    es: {
      code_free_mail_limit: "Free incluye un correo y un calendario. Quita el que tienes primero, o cambia a Pro para conectar más.",
      wrong: "Algo salió mal. Inténtalo de nuevo.",
      off: "Apagado", read: "Leer", draft: "Borrador", change: "Cambiar",
      access: "Acceso",
      levelHelp: "Leer: consultar cosas. Borrador: también redacta borradores que tú envías. Cambiar: también envía, crea y borra; cada cambio te pregunta antes, hasta que le digas a un Bot que deje de preguntar.",
      g_mail: "Correo, calendario y archivos", g_talk: "Habla con tu equipo", g_notes: "Notas y documentos", g_money: "Cobra", g_plan: "Planea el trabajo",
      g_make: "Crea contenido", g_customers: "Clientes", g_research: "Investigación", g_build: "Construye y publica", g_numbers: "Conoce tus números",
      g_other: "Más apps", g_mine: "Agregadas por ti", g_own: "Agrega la tuya", g_soon: "Próximamente",
      effGh: "Inicia sesión", effTap: "Un toque", effKey: "Pega clave", effSetup: "{n} min", effMin: "{n} min", effGuided: "Con guía",
      builder: "Builder", pro: "Pro", notReviewed: "Sin revisar",
      comingNext: "Próximamente: {names}", tellMeWhen: "Avísame cuando esté lista:", readyToAdd: "{name} ya está lista para agregar", tellMe: "Avísame cuando esté", noted: "Anotado", soonLabel: "Avísame cuando {name} esté lista",
      yourApps: "Tus apps", addAnApp: "Agregar una app", searchApps: "Buscar apps",
      notHere: "¿No está aquí?", addByAddr: "Agrégala con su dirección.",
      addAnother: "Agregar otra app", addAnotherSub: "Cualquier dirección", newTag: "Nuevo", newLine: "Nueva. Todavía no hemos iniciado sesión en esta nosotros mismos. Si no conecta, díselo a tu Bot.", proLock: "Agregar tus propias apps es parte de Pro.",
      connected: "Conectada", needsSetup: "Falta configurar", on: "Activa", signAgain: "Inicia sesión otra vez", reconnectChange: "Reconecta para que los Bots archiven, etiqueten y envíen a la papelera", notSignedIn: "Sin sesión", noKeyYet: "Sin clave", paused: "En pausa",
      noBots: "Ningún Bot puede usarla",
      mayRead: "leer", mayDraft: "leer y redactar borradores", mayChange: "leer, redactar y cambiar", mayOne: "{bot} puede {what}",
      loading: "Cargando...", didntLoad: "No se pudo cargar",
      noKey: "Todavía no se pueden conectar apps. {bot} puede configurarlo por ti.", askSetupBtn: "Pídele a {bot} que lo configure",
      askMsgAll: "Por favor ayúdame a configurar las conexiones de las apps (ventana Apps)",
      close: "Cerrar", sheetAny: "Cualquier app que te dé una dirección para conectarla", addGoogle: "Agregar una cuenta de Google", anotherGoogle: "Otra cuenta de Google",
      whoCan: "Quién puede usarla", whichBots: "¿Qué Bots pueden usarla?", whichHint: "Tu Bot principal empieza en Leer y redactar borradores. Los demás Bots quedan apagados. Puedes cambiarlo aquí.", whichHintRead: "Tu Bot principal empieza solo en Leer. Los demás Bots quedan apagados. Puedes cambiarlo aquí.",
      done: "Listo", newBots: "Bots nuevos",
      services: "Servicios", add: "Agregar", remove: "Quitar", removeX: "Quitar {name}", svcConn: ", conectado", svcNot: ", sin sesión",
      phId: "Número de id de PostHog", phWhere: "Dónde está", phUs: "EE. UU. (us.posthog.com)", phEu: "Europa (eu.posthog.com)", phHost: "Servidor de PostHog", keyH: "Clave", keySet: "Guardada", keyPlaceholder: "Pega la clave", keyFor: "Clave de {name}", save: "Guardar", changeBtn: "Cambiar",
      saveKey: "Guardar clave",
      whichAccount: "Qué cuenta", labelPh: "Trabajo, Personal...", labelFor: "Etiqueta de la otra cuenta", labelIn: "Etiqueta: Trabajo, Personal...",
      connect: "Conectar", connectX: "Conectar {name}", signIn: "Iniciar sesión", signOut: "Cerrar sesión", anotherAcct: "Agregar otra cuenta", optsShow: "Ver opciones de la cuenta",
      removeSure: "¿Quitar <strong>{name}</strong>? Los Bots pierden el acceso y tendrías que iniciar sesión de nuevo para volver a agregarla.", cancel: "Cancelar",
      pickOne: "Elige al menos un servicio.",
      toast_signedOut: "Sesión cerrada", toast_removed: "Quitada", toast_added: "Agregada", toast_addedSign: "Agregada. Inicia sesión para conectarla.", toast_addedSvc: "Agregado. Inicia sesión otra vez para usarlo.",
      toast_keySaved: "Clave guardada", toast_appKeySaved: "Clave de la app de {app} guardada", toast_saved: "Guardado", toast_allowed: "Permitido",
      guideText: "Inicia sesión en {app} en tu computadora de VectoBots y deja que tu Bot haga el resto.",
      guideBtn: "Pedir a {bot} que lo configure", guideNoBot: "Primero agrega un Bot, y él puede configurarlo por ti.",
      askMsgApp: "Por favor configura {app} por mí. Yo inicio sesión en la computadora de VectoBots.",
      byHand: "Hacerlo a mano", appKey: "Clave de la app de {app}", oneTime: "Configuración de una sola vez",
      clientId: "ID de cliente", clientSecret: "Secreto de cliente", savedPaste: "Guardado. Pega uno nuevo para cambiarlo.", howGet: "Cómo obtenerla",
      stepsGoogle: `<ol class="ap-steps">
      <li>En <a href="https://console.cloud.google.com/projectcreate" target="_blank" rel="noopener">Google Cloud</a>, crea un proyecto llamado {product}. Únete al <a href="https://developers.google.com/workspace/preview" target="_blank" rel="noopener">Workspace Developer Preview</a> con la misma cuenta.</li>
      <li>Activa las <a href="https://console.cloud.google.com/flows/enableapi?apiid=gmail.googleapis.com,drive.googleapis.com,docs.googleapis.com,sheets.googleapis.com,slides.googleapis.com,calendar-json.googleapis.com,people.googleapis.com" target="_blank" rel="noopener">APIs de Google</a> y sus <a href="https://console.cloud.google.com/flows/enableapi?apiid=gmailmcp.googleapis.com,drivemcp.googleapis.com,docsmcp.googleapis.com,sheetsmcp.googleapis.com,slidesmcp.googleapis.com,calendarmcp.googleapis.com" target="_blank" rel="noopener">servicios MCP</a>.</li>
      <li>Google Auth Platform: <b>Interno</b> si tu Workspace solo da acceso a su propia gente; si no, <b>Externo</b> y luego <b>Publicar app</b> (nunca la dejes en Prueba: las sesiones se cierran a los 7 días). En Acceso a datos agrega los permisos de Gmail, Calendar, Drive, Docs, Sheets y Slides.</li>
      <li>Clientes: un cliente de <b>Aplicación web</b> con esta dirección de redireccionamiento: <code class="ap-code">{redirect}</code> y marcada la opción <b>Usar este cliente para un agente de IA</b>.</li>
      <li>Agrega un secreto y copia aquí el ID de cliente y el secreto.</li></ol>`,
      stepsSlack: `<ol class="ap-steps">
      <li>Abre tu app de {product} en <a href="https://api.slack.com/apps" target="_blank" rel="noopener">api.slack.com/apps</a>, o crea una con <code class="ap-code">deploy/slack-app-manifest.yaml</code>.</li>
      <li>OAuth y permisos: agrega la dirección de redireccionamiento <code class="ap-code">{redirect}</code> y los permisos de usuario de ese manifiesto.</li>
      <li>Información básica: copia aquí el ID y el secreto de cliente.</li></ol>`,
      stepsOther: `<ol class="ap-steps"><li>Crea una app en la página de desarrolladores del servicio con esta dirección de redireccionamiento: <code class="ap-code">{redirect}</code>.</li><li>Copia aquí su ID y su secreto de cliente.</li></ol>`,
      addrLabel: "Dirección", addrPh: "https://", nameLabel: "Nombre", namePh: "Se llena con la dirección",
      addSign: "Agregar e iniciar sesión", whoMay: "¿Quién puede usarla?", whoNote: "Solo leer. Los demás Bots quedan apagados.",
      advanced: "Avanzado", signHow: "Inicio de sesión", signAuto: "Búscalo por mí", signOauth: "Iniciar sesión con la app", signKey: "Pegar una clave", signNone: "Sin inicio de sesión",
      advHelp: "Elige otra forma de iniciar sesión solo si la automática falla.",
      fine: "VectoBots no la ha revisado. Todo lo que pueda cambiar te pregunta antes.",
      httpsOnly: "Solo direcciones https.", checking: "Revisando la dirección...",
      pausedBanner: "En pausa: sus herramientas cambiaron.", reviewAllow: "Permitir de nuevo",
      vaultLead: "Tus contraseñas, cifradas.", vaultPasswords: "Contraseñas", vaultSub: "Agrega, importa y busca tus contraseñas. Los Bots nunca las ven.", openVault: "Abrir Bóveda", vaultSummary: "Tus contraseñas", vaultTitle: "Bóveda",
      sumStart: "Gmail, Calendar, Drive, Slack y más", sumNone: "Ninguna todavía. Agrega Google, Notion o Slack", sumOn: "{on} conectadas", sumWait: ", {off} esperándote",
      words: "cuentas conectadas plugins conectar apps correo calendario archivos notas pagos clientes acceso accounts connected apps gmail email calendar drive docs sheets slides slack notion github google vercel canva supabase linear asana stripe mcp access stdio local n8n make zapier bridges",
      appsTitle: "Apps",
      doorAll: "Todas", door1: "MCP oficiales y locales", door2: "Apps del plan de IA", door3: "Puentes (n8n / Make)", doorTabsAria: "Puertas de conectores",
      door2Title: "Apps de tu suscripción de IA", door2Sub: "Conecta apps dentro de tu cuenta de Antigravity (agy), Claude o ChatGPT y elige qué Bots pueden leer o pedir permiso para actuar.",
      door2Empty: "Cambia un Bot a un plan de Antigravity, Claude o ChatGPT para heredar las apps de tu suscripción.",
      door3Title: "Puentes de automatización (n8n / Make / Zapier)", door3Sub: "Conecta flujos externos con tus Bots. Los pasos riesgosos se pausan en Hoy para aprobar o denegar desde tu teléfono.",
      bridgeName: "Nombre del puente", bridgeNamePh: "ej. Aprobación de alta de cliente", bridgePlatform: "Plataforma", bridgeBot: "Bot asignado", bridgeCustom: "Webhook personalizado",
      bridgeAllow: "Dominios permitidos de respuesta (opcional)", bridgeAllowPh: "hooks.n8n.cloud, hook.us1.make.com",
      bridgeReqApp: "Pausar siempre en mi teléfono para aprobar", bridgeCreate: "Crear puente", bridgeSaving: "Creando...",
      bridgeCreated: "Puente listo — copia su secreto ahora (solo se muestra una vez)", bridgeEndpoint: "Dirección webhook", bridgeSecretLabel: "Secreto de firma",
      bridgeCopy: "Copiar", bridgeCopied: "Copiado", bridgePause: "Pausar", bridgeResume: "Reanudar", bridgeDelete: "Eliminar",
      bridgePaused: "Pausado", bridgeActive: "Activo", bridgeNone: "Aún no hay puentes. Crea uno arriba para conectar n8n, Make o Zapier.",
      bridgeNeedName: "Escribe un nombre para el puente.", bridgeNeedBot: "Elige un Bot primero.",
      runsTitle: "Ejecuciones recientes", runsNone: "Aún no hay ejecuciones.", runsOpenToday: "Revisar en Hoy",
      dec_approved: "Aprobado", dec_denied: "Denegado", dec_expired: "Expirado", dec_closed: "Cerrado",
      status_awaiting_approval: "Esperando tu OK", status_completed: "Completado", status_denied: "Denegado", status_approved: "Enviando respuesta", status_callback_failed: "Falló respuesta",
      startersTitle: "Plantillas iniciales", startersSub: "Flujos listos para importar con marcadores — sin secretos.",
      starterCopy: "Copiar JSON", starterDownload: "Descargar JSON",
      bpTitle: "Planos portables de Bot", bpSub: "Exporta rol, reglas y rutinas sin llaves, chats ni memoria privada. Las rutinas importadas siempre inician en pausa.",
      bpChooseBot: "Bot a exportar", bpExportJson: "Exportar JSON", bpExportMd: "Exportar Markdown",
      bpImportLabel: "Importar un plano JSON", bpImportPh: "Pega aquí un JSON vectobots-blueprint v2...",
      bpImportBtn: "Importar plano", bpImporting: "Importando...", bpImportEmpty: "Pega primero el JSON de un plano.",
      bpImported: "Se creó \"{name}\" con {n} rutinas en pausa.", bpLoading: "Cargando puentes...",
      stdioTile: "MCP stdio local", stdioSub: "Corre local en el servidor", stdioSheetSub: "Se inicia dentro de botd con llaves selladas y aprobaciones.",
      stdioPresets: "Plantillas iniciales", stdioCmd: "Comando", stdioArgs: "Argumentos", stdioEnv: "Secretos de entorno (opcional)",
      stdioAddEnv: "+ Agregar variable", stdioEnvKey: "NOMBRE_VAR", stdioEnvVal: "Valor secreto",
      stdioNoKey: "Las variables secretas requieren una clave de plugins en el servidor. Déjalo vacío si no se necesita.",
      stdioTest: "Probar conexión", stdioTesting: "Probando conexión...", stdioOk: "{n} herramientas detectadas",
      stdioFail: "Falló la conexión: {err}", stdioLocalHost: "MCP local (stdio)", stdioModeHttps: "HTTPS remoto", stdioModeLocal: "Stdio local",
      stdioNeedCmd: "Elige un comando válido (npx, uvx, node, python3, python, docker).",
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

  const levels = () => [["", t("off")], ["read", t("read")], ["draft", t("draft")], ["change", t("change")]];
  // The job groups, in the order they show.
  const GROUPS = ["mail", "talk", "notes", "money", "plan", "make", "customers", "research", "build", "numbers"];
  // Used only when the server does not send group yet.
  const GROUP_OF = { google: "mail", gmail: "mail", calendar: "mail", drive: "mail", microsoft: "mail", slack: "talk", notion: "notes", stripe: "money", asana: "plan", linear: "plan", canva: "make", buffer: "make", higgsfield: "make", hubspot: "customers", firecrawl: "research", github: "build", vercel: "build", supabase: "build", figma: "build", posthog: "numbers" };
  // Apps that sign in through the customer's own app on the vendor's site: the Bot does the setup.
  const APPNAME = { google: "Google", slack: "Slack", microsoft: "Microsoft", hubspot: "HubSpot" };
  const appName = (app) => APPNAME[app] || (app ? app[0].toUpperCase() + app.slice(1) : "");
  // The services of a Google account, in the order they show.
  const GOOGLE = [["gmail", "Gmail"], ["calendar", "Calendar"], ["drive", "Drive"], ["docs", "Docs"], ["sheets", "Sheets"], ["slides", "Slides"]];
  const GOOGLE_START = ["gmail", "calendar", "drive"];
  // Marks, inlined (no requests at runtime). [brand colour, path, viewBox (default 0 0 24 24), fill rule (default nonzero)]. Figma, Firecrawl and PostHog are the official marks from their brand kits;
  // the rest are Simple Icons (CC0). Sources: apps-launch/LOGO-SOURCES.md. Apps without one (Higgsfield) get a letter.
  const MARKS = {
    gmail: ["EA4335", "M24 5.457v13.909c0 .904-.732 1.636-1.636 1.636h-3.819V11.73L12 16.64l-6.545-4.91v9.273H1.636A1.636 1.636 0 0 1 0 19.366V5.457c0-2.023 2.309-3.178 3.927-1.964L5.455 4.64 12 9.548l6.545-4.91 1.528-1.145C21.69 2.28 24 3.434 24 5.457z"],
    calendar: ["4285F4", "M18.316 5.684H24v12.632h-5.684V5.684zM5.684 24h12.632v-5.684H5.684V24zM18.316 5.684V0H1.895A1.894 1.894 0 0 0 0 1.895v16.421h5.684V5.684h12.632zm-7.207 6.25v-.065c.272-.144.5-.349.687-.617s.279-.595.279-.982c0-.379-.099-.72-.3-1.025a2.05 2.05 0 0 0-.832-.714 2.703 2.703 0 0 0-1.197-.257c-.6 0-1.094.156-1.481.467-.386.311-.65.671-.793 1.078l1.085.452c.086-.249.224-.461.413-.633.189-.172.445-.257.767-.257.33 0 .602.088.816.264a.86.86 0 0 1 .322.703c0 .33-.12.589-.36.778-.24.19-.535.284-.886.284h-.567v1.085h.633c.407 0 .748.109 1.02.327.272.218.407.499.407.843 0 .336-.129.614-.387.832s-.565.327-.924.327c-.351 0-.651-.103-.897-.311-.248-.208-.422-.502-.521-.881l-1.096.452c.178.616.505 1.082.977 1.401.472.319.984.478 1.538.477a2.84 2.84 0 0 0 1.293-.291c.382-.193.684-.458.902-.794.218-.336.327-.72.327-1.149 0-.429-.115-.797-.344-1.105a2.067 2.067 0 0 0-.881-.689zm2.093-1.931l.602.913L15 10.045v5.744h1.187V8.446h-.827l-2.158 1.557zM22.105 0h-3.289v5.184H24V1.895A1.894 1.894 0 0 0 22.105 0zm-3.289 23.5l4.684-4.684h-4.684V23.5zM0 22.105C0 23.152.848 24 1.895 24h3.289v-5.184H0v3.289z"],
    drive: ["4285F4", "M12.01 1.485c-2.082 0-3.754.02-3.743.047.01.02 1.708 3.001 3.774 6.62l3.76 6.574h3.76c2.081 0 3.753-.02 3.742-.047-.005-.02-1.708-3.001-3.775-6.62l-3.76-6.574zm-4.76 1.73a789.828 789.861 0 0 0-3.63 6.319L0 15.868l1.89 3.298 1.885 3.297 3.62-6.335 3.618-6.33-1.88-3.287C8.1 4.704 7.255 3.22 7.25 3.214zm2.259 12.653-.203.348c-.114.198-.96 1.672-1.88 3.287a423.93 423.948 0 0 1-1.698 2.97c-.01.026 3.24.042 7.222.042h7.244l1.796-3.157c.992-1.734 1.85-3.23 1.906-3.323l.104-.167h-7.249z"],
    docs: ["4285F4", "M14.727 6.727H14V0H4.91c-.905 0-1.637.732-1.637 1.636v20.728c0 .904.732 1.636 1.636 1.636h14.182c.904 0 1.636-.732 1.636-1.636V6.727h-6zm-.545 10.455H7.09v-1.364h7.09v1.364zm2.727-3.273H7.091v-1.364h9.818v1.364zm0-3.273H7.091V9.273h9.818v1.363zM14.727 6h6l-6-6v6z"],
    sheets: ["34A853", "M11.318 12.545H7.91v-1.909h3.41v1.91zM14.728 0v6h6l-6-6zm1.363 10.636h-3.41v1.91h3.41v-1.91zm0 3.273h-3.41v1.91h3.41v-1.91zM20.727 6.5v15.864c0 .904-.732 1.636-1.636 1.636H4.909a1.636 1.636 0 0 1-1.636-1.636V1.636C3.273.732 4.005 0 4.909 0h9.318v6.5h6.5zm-3.273 2.773H6.545v7.909h10.91v-7.91zm-6.136 4.636H7.91v1.91h3.41v-1.91z"],
    slides: ["FBBC04", "M16.09 15.273H7.91v-4.637h8.18v4.637zm1.728-8.523h2.91v15.614c0 .904-.733 1.636-1.637 1.636H4.909a1.636 1.636 0 0 1-1.636-1.636V1.636C3.273.732 4.005 0 4.909 0h9.068v6.75h3.841zm-.363 2.523H6.545v7.363h10.91V9.273zm-2.728-5.979V6h6.001l-6-6v3.294z"],
    notion: ["000000", "M4.459 4.208c.746.606 1.026.56 2.428.466l13.215-.793c.28 0 .047-.28-.046-.326L17.86 1.968c-.42-.326-.981-.7-2.055-.607L3.01 2.295c-.466.046-.56.28-.374.466zm.793 3.08v13.904c0 .747.373 1.027 1.214.98l14.523-.84c.841-.046.935-.56.935-1.167V6.354c0-.606-.233-.933-.748-.887l-15.177.887c-.56.047-.747.327-.747.933zm14.337.745c.093.42 0 .84-.42.888l-.7.14v10.264c-.608.327-1.168.514-1.635.514-.748 0-.935-.234-1.495-.933l-4.577-7.186v6.952L12.21 19s0 .84-1.168.84l-3.222.186c-.093-.186 0-.653.327-.746l.84-.233V9.854L7.822 9.76c-.094-.42.14-1.026.793-1.073l3.456-.233 4.764 7.279v-6.44l-1.215-.139c-.093-.514.28-.887.747-.933zM1.936 1.035l13.31-.98c1.634-.14 2.055-.047 3.082.7l4.249 2.986c.7.513.934.653.934 1.213v16.378c0 1.026-.373 1.634-1.68 1.726l-15.458.934c-.98.047-1.448-.093-1.962-.747l-3.129-4.06c-.56-.747-.793-1.306-.793-1.96V2.667c0-.839.374-1.54 1.447-1.632z"],
    github: ["181717", "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"],
    vercel: ["000000", "m12 1.608 12 20.784H0Z"],
    supabase: ["3FCF8E", "M11.9 1.036c-.015-.986-1.26-1.41-1.874-.637L.764 12.05C-.33 13.427.65 15.455 2.409 15.455h9.579l.113 7.51c.014.985 1.259 1.408 1.873.636l9.262-11.653c1.093-1.375.113-3.403-1.645-3.403h-9.642z"],
    linear: ["5E6AD2", "M2.886 4.18A11.982 11.982 0 0 1 11.99 0C18.624 0 24 5.376 24 12.009c0 3.64-1.62 6.903-4.18 9.105L2.887 4.18ZM1.817 5.626l16.556 16.556c-.524.33-1.075.62-1.65.866L.951 7.277c.247-.575.537-1.126.866-1.65ZM.322 9.163l14.515 14.515c-.71.172-1.443.282-2.195.322L0 11.358a12 12 0 0 1 .322-2.195Zm-.17 4.862 9.823 9.824a12.02 12.02 0 0 1-9.824-9.824Z"],
    asana: ["F06A6A", "M18.78 12.653c-2.882 0-5.22 2.336-5.22 5.22s2.338 5.22 5.22 5.22 5.22-2.34 5.22-5.22-2.336-5.22-5.22-5.22zm-13.56 0c-2.88 0-5.22 2.337-5.22 5.22s2.338 5.22 5.22 5.22 5.22-2.338 5.22-5.22-2.336-5.22-5.22-5.22zm12-6.525c0 2.883-2.337 5.22-5.22 5.22-2.882 0-5.22-2.337-5.22-5.22 0-2.88 2.338-5.22 5.22-5.22 2.883 0 5.22 2.34 5.22 5.22z"],
    stripe: ["635BFF", "M13.976 9.15c-2.172-.806-3.356-1.426-3.356-2.409 0-.831.683-1.305 1.901-1.305 2.227 0 4.515.858 6.09 1.631l.89-5.494C18.252.975 15.697 0 12.165 0 9.667 0 7.589.654 6.104 1.872 4.56 3.147 3.757 4.992 3.757 7.218c0 4.039 2.467 5.76 6.476 7.219 2.585.92 3.445 1.574 3.445 2.583 0 .98-.84 1.545-2.354 1.545-1.875 0-4.965-.921-6.99-2.109l-.9 5.555C5.175 22.99 8.385 24 11.714 24c2.641 0 4.843-.624 6.328-1.813 1.664-1.305 2.525-3.236 2.525-5.732 0-4.128-2.524-5.851-6.594-7.305h.003z"],
    google: ["4285F4", "M12.48 10.92v3.28h7.84c-.24 1.84-.853 3.187-1.787 4.133-1.147 1.147-2.933 2.4-6.053 2.4-4.827 0-8.6-3.893-8.6-8.72s3.773-8.72 8.6-8.72c2.6 0 4.507 1.027 5.907 2.347l2.307-2.307C18.747 1.44 16.133 0 12.48 0 5.867 0 .307 5.387.307 12s5.56 12 12.173 12c3.573 0 6.267-1.173 8.373-3.36 2.16-2.16 2.84-5.213 2.84-7.667 0-.76-.053-1.467-.173-2.053H12.48z"],
    slack: ["4A154B","M5.042 15.165a2.528 2.528 0 0 1-2.52 2.523A2.528 2.528 0 0 1 0 15.165a2.527 2.527 0 0 1 2.522-2.52h2.52v2.52zM6.313 15.165a2.527 2.527 0 0 1 2.521-2.52 2.527 2.527 0 0 1 2.521 2.52v6.313A2.528 2.528 0 0 1 8.834 24a2.528 2.528 0 0 1-2.521-2.522v-6.313zM8.834 5.042a2.528 2.528 0 0 1-2.521-2.52A2.528 2.528 0 0 1 8.834 0a2.528 2.528 0 0 1 2.521 2.522v2.52H8.834zM8.834 6.313a2.528 2.528 0 0 1 2.521 2.521 2.528 2.528 0 0 1-2.521 2.521H2.522A2.528 2.528 0 0 1 0 8.834a2.528 2.528 0 0 1 2.522-2.521h6.312zM18.956 8.834a2.528 2.528 0 0 1 2.522-2.521A2.528 2.528 0 0 1 24 8.834a2.528 2.528 0 0 1-2.522 2.521h-2.522V8.834zM17.688 8.834a2.528 2.528 0 0 1-2.523 2.521 2.527 2.527 0 0 1-2.52-2.521V2.522A2.527 2.527 0 0 1 15.165 0a2.528 2.528 0 0 1 2.523 2.522v6.312zM15.165 18.956a2.528 2.528 0 0 1 2.523 2.522A2.528 2.528 0 0 1 15.165 24a2.527 2.527 0 0 1-2.52-2.522v-2.522h2.52zM15.165 17.688a2.527 2.527 0 0 1-2.52-2.523 2.526 2.526 0 0 1 2.52-2.52h6.313A2.527 2.527 0 0 1 24 15.165a2.528 2.528 0 0 1-2.522 2.523h-6.313z"],
    canva: ["00C4CC","M12 0C5.373 0 0 5.373 0 12s5.373 12 12 12 12-5.373 12-12S18.627 0 12 0zM6.962 7.68c.754 0 1.337.549 1.405 1.2.069.583-.171 1.097-.822 1.406-.343.171-.48.172-.549.069-.034-.069 0-.137.069-.206.617-.514.617-.926.548-1.508-.034-.378-.308-.618-.583-.618-1.2 0-2.914 2.674-2.674 4.629.103.754.549 1.646 1.509 1.646.308 0 .65-.103.96-.24.5-.264.799-.47 1.097-.8-.073-.885.704-2.046 1.851-2.046.515 0 .926.205.96.583.068.514-.377.582-.514.582s-.378-.034-.378-.17c-.034-.138.309-.07.275-.378-.035-.206-.24-.274-.446-.274-.72 0-1.131.994-1.029 1.611.035.275.172.549.447.549.205 0 .514-.31.617-.755.068-.308.343-.514.583-.514.102 0 .17.034.205.171v.138c-.034.137-.137.548-.102.651 0 .069.034.171.17.171.092 0 .436-.18.777-.459.117-.59.253-1.298.253-1.357.034-.24.137-.48.617-.48.103 0 .171.034.205.171v.138l-.136.617c.445-.583 1.097-.994 1.508-.994.172 0 .309.102.309.274 0 .103 0 .274-.069.446-.137.377-.309.96-.412 1.474 0 .137.035.274.207.274.171 0 .685-.206 1.096-.754l.007-.004c-.002-.068-.007-.134-.007-.202 0-.411.035-.754.104-.994.068-.274.411-.514.617-.514.103 0 .205.069.205.171 0 .035 0 .103-.034.137-.137.446-.24.857-.24 1.269 0 .24.034.582.102.788 0 .034.035.069.07.069.068 0 .548-.445.89-1.028-.308-.206-.48-.549-.48-.96 0-.72.446-1.097.858-1.097.343 0 .617.24.617.72 0 .308-.103.65-.274.96h.102a.77.77 0 0 0 .584-.24.293.293 0 0 1 .134-.117c.335-.425.83-.74 1.41-.74.48 0 .924.205.959.582.068.515-.378.618-.515.618l-.002-.002c-.138 0-.377-.035-.377-.172 0-.137.309-.068.274-.376-.034-.206-.24-.275-.446-.275-.686 0-1.13.891-1.028 1.611.034.275.171.583.445.583.206 0 .515-.308.652-.754.068-.274.343-.514.583-.514.103 0 .17.034.205.171 0 .069 0 .206-.137.652-.17.308-.171.48-.137.617.034.274.171.48.309.583.034.034.068.102.068.102 0 .069-.034.138-.137.138-.034 0-.068 0-.103-.035-.514-.205-.72-.548-.789-.891-.205.24-.445.377-.72.377-.445 0-.89-.411-.96-.926a1.609 1.609 0 0 1 .075-.649c-.203.13-.422.203-.623.203h-.17c-.447.652-.927 1.098-1.27 1.303a.896.896 0 0 1-.377.104c-.068 0-.171-.035-.205-.104-.095-.152-.156-.392-.193-.667-.481.527-1.145.805-1.453.805-.343 0-.548-.206-.582-.55v-.376c.102-.754.377-1.2.377-1.337a.074.074 0 0 0-.069-.07c-.24 0-1.028.824-1.166 1.373l-.103.445c-.068.309-.377.515-.582.515-.103 0-.172-.035-.206-.172v-.137l.046-.233c-.435.31-.87.508-1.075.508-.308 0-.48-.172-.514-.412-.206.274-.445.412-.754.412-.352 0-.696-.24-.862-.593-.244.275-.523.553-.852.764-.48.309-1.028.549-1.68.549-.582 0-1.097-.309-1.371-.583-.412-.377-.651-.96-.686-1.509-.205-1.68.823-3.84 2.4-4.8.378-.205.755-.343 1.132-.343zm9.77 3.291c-.104 0-.172.172-.172.343 0 .274.137.583.309.755a1.74 1.74 0 0 0 .102-.583c0-.343-.137-.515-.24-.515z"],
    hubspot: ["FF7A59","M18.164 7.93V5.084a2.198 2.198 0 001.267-1.978v-.067A2.2 2.2 0 0017.238.845h-.067a2.2 2.2 0 00-2.193 2.193v.067a2.196 2.196 0 001.252 1.973l.013.006v2.852a6.22 6.22 0 00-2.969 1.31l.012-.01-7.828-6.095A2.497 2.497 0 104.3 4.656l-.012.006 7.697 5.991a6.176 6.176 0 00-1.038 3.446c0 1.343.425 2.588 1.147 3.607l-.013-.02-2.342 2.343a1.968 1.968 0 00-.58-.095h-.002a2.033 2.033 0 102.033 2.033 1.978 1.978 0 00-.1-.595l.005.014 2.317-2.317a6.247 6.247 0 104.782-11.134l-.036-.005zm-.964 9.378a3.206 3.206 0 113.215-3.207v.002a3.206 3.206 0 01-3.207 3.207z"],
    buffer: ["231F20","M1.371 5.476L11.943 0l10.686 5.476-10.686 5.495zm3.36 4.81l7.212 3.547 7.288-3.547 3.398 1.655-10.686 5.202L1.371 11.94zm0 6.171l7.212 3.911 7.288-3.91 3.398 1.815L11.943 24 1.371 18.273z"],
    microsoft: ["00A4EF","M0 0v11.408h11.408V0zm12.594 0v11.408H24V0zM0 12.594V24h11.408V12.594zm12.594 0V24H24V12.594z"],
    icloud: ["3693F3","M13.762 4.29a6.51 6.51 0 0 0-5.669 3.332 3.571 3.571 0 0 0-1.558-.36 3.571 3.571 0 0 0-3.516 3A4.918 4.918 0 0 0 0 14.796a4.918 4.918 0 0 0 4.92 4.914 4.93 4.93 0 0 0 .617-.045h14.42c2.305-.272 4.041-2.258 4.043-4.589v-.009a4.594 4.594 0 0 0-3.727-4.508 6.51 6.51 0 0 0-6.511-6.27z"],
    figma: ["F24E1E","M354.969 546.036C324.285 526.042 304 491.426 304 452.071C304 390.176 354.176 340 416.071 340H608.085C669.98 340 720.156 390.176 720.156 452.071C720.156 491.426 699.872 526.042 669.187 546.036C699.872 566.03 720.156 600.647 720.156 640.001C720.156 701.896 669.98 752.072 608.085 752.072H606.042C576.784 752.072 550.144 740.86 530.185 722.498V826.907C530.185 889.494 478.911 940 416.579 940C354.811 940 304 889.951 304 827.929C304 788.575 324.284 753.959 354.967 733.965C324.284 713.971 304 679.355 304 640.001C304 600.647 324.285 566.03 354.969 546.036ZM530.185 640.001C530.185 681.896 564.148 715.858 606.042 715.858H608.085C649.98 715.858 683.942 681.896 683.942 640.001C683.942 598.106 649.98 564.144 608.085 564.144H606.042C564.148 564.144 530.185 598.106 530.185 640.001ZM493.971 564.144H416.071C374.176 564.144 340.214 598.106 340.214 640.001C340.214 681.811 374.039 715.72 415.816 715.858L415.935 715.858L493.971 715.858V564.144ZM416.071 752.072C415.986 752.072 415.901 752.072 415.816 752.072C374.039 752.209 340.214 786.119 340.214 827.929C340.214 869.697 374.557 903.786 416.579 903.786C459.165 903.786 493.971 869.24 493.971 826.907V752.072H416.071ZM493.971 527.928H416.071C374.176 527.928 340.214 493.966 340.214 452.071C340.214 410.176 374.176 376.214 416.071 376.214H493.971V527.928ZM608.085 527.928H530.185V376.214H608.085C649.98 376.214 683.942 410.176 683.942 452.071C683.942 493.966 649.98 527.928 608.085 527.928Z","212.08 340 600 600","evenodd"],
    firecrawl: ["FA5D19","M166.862 90.7716C155.812 94.0514 147.483 101.471 141.383 109.53C140.073 111.26 137.343 109.96 137.863 107.841C149.543 59.8136 134.113 19.896 86.0157 0.247269C83.5758 -0.752669 81.0359 1.43719 81.6759 3.99704C103.555 91.8416 11.5294 84.432 23.1588 184.016C23.3588 185.726 21.4389 186.896 20.039 185.896C15.6792 182.766 10.8095 176.236 7.46963 171.647C6.48968 170.297 4.36978 170.677 3.9198 172.287C1.25994 181.906 0 190.965 0 199.965C0 234.963 17.9891 265.771 45.2177 283.63C46.7777 284.65 48.7776 283.19 48.2476 281.4C46.8477 276.7 46.0577 271.74 45.9977 266.611C45.9977 263.461 46.1977 260.241 46.6877 257.241C47.8276 249.702 50.4475 242.522 54.8473 235.983C69.9365 213.334 100.185 191.455 95.3552 161.747C95.0453 159.867 97.2651 158.627 98.6651 159.917C119.974 179.386 124.194 205.575 120.694 229.063C120.394 231.103 122.954 232.193 124.244 230.593C127.504 226.513 131.483 222.933 135.813 220.244C136.893 219.574 138.333 220.084 138.743 221.284C141.153 228.293 144.733 234.873 148.113 241.452C152.152 249.362 154.302 258.391 153.962 267.951C153.792 272.6 153.022 277.1 151.732 281.38C151.182 283.19 153.162 284.7 154.752 283.66C182.001 265.801 200 234.993 200 199.975C200 187.806 197.87 175.876 193.84 164.697C185.391 141.248 163.952 123.64 169.372 93.0815C169.632 91.6216 168.282 90.3517 166.862 90.7716Z","-42 0 284 284"],
    posthog: ["F54E00","M.87 19.13a.5.5 0 0 0-.87.34v5.94a2.6 2.6 0 0 0 2.59 2.58H7.8a.5.5 0 0 0 .37-.84zM.86 8.4c-.3-.32-.86-.1-.86.36v6.73q0 .2.13.34l8.81 9.68 1.8 2.06v-8.82zM4.59.82A2.67 2.67 0 0 0 0 2.68v1.93q0 .4.27.69l10.47 10.95v-9.1z M11.36 28h7.08a.5.5 0 0 0 .36-.85l-8.05-8.4v8.8l.23.28q.16.17.38.17m-.61-11.76 8.84 9.25 2.1 2.33q.1.11.27.14V18.7L10.75 7.15zm0-13.7v1.41a2 2 0 0 0 .55 1.28L21.96 16.2V7.65L15.32.8a2.67 2.67 0 0 0-4.57 1.71z M22.06 28h7.76a.5.5 0 0 0 .36-.86l-8.22-8.45v9.27l.09.02zM31 25.49l1.13 1.14c.32.31.85.09.85-.35v-7.3l-.49-.51L21.96 7.64v8.55zM22.52 5.73l9.62 9.89c.3.32.86.1.86-.35V7.46L26.56.82a2.67 2.67 0 0 0-4.59 1.84v1.7c0 .51.2 1 .57 1.37z M50 23.34-.35-.05A4.5 4.5 0 0 1 47 21.97L35.56 10.1c-.3-.33-.86-.1-.86.35V27.5c0 .27.22.5.5.5h13.78c1.48 0 2.67-1.2 2.67-2.67v-.1a1.9 1.9 0 0 0-1.67-1.89zm-10.81.2a1.8 1.8 0 1 1 0-3.58 1.8 1.8 0 0 1 0 3.58","-0.35 -19.57 52 52"],
  };
  MARKS.outlook = MARKS.microsoft;
  const X = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  // Small per-viewer memory: which apps had their Bot choice confirmed.
  const store = {
    get(k, d) { try { const v = JSON.parse(localStorage.getItem(k)); return v ?? d; } catch { return d; } },
    set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* private window */ } },
  };
  // "Tell me when": the server's list (data.interest) when it sends one, plus what this device remembers (offline, or an older server).
  const interest = () => store.get("mb-apps-interest", {});
  const isNoted = (id) => !!interest()[id] || (Array.isArray(data?.interest) && data.interest.includes(id));
  const locked = () => !!(MB.saas && data?.pro === false); // Free (SaaS only): self-hosted open-source unlocks custom connectors
  const chosenIds = () => store.get("mb-apps-chosen", []);
  const markChosen = (ids) => { const s = new Set(chosenIds()); ids.forEach((i) => s.add(i)); store.set("mb-apps-chosen", [...s]); };

  let data = null;
  let stdioData = null;
  let door = "all"; // "all" | "door1" | "door2" | "door3"
  let error = "";
  let busy = false;
  let host = null;
  let query = ""; // the search box on the Apps tab
  let sheet = null; // { key, ret, el, note, confirm, addLabel, change, probe, stdioTest }
  let bridgesData = null;
  let startersData = null;
  let newBridgeSecret = null;
  let bridgeErr = "";
  let bpStatus = "";
  let bpBotId = "";
  let bpImportText = "";
  let bridgesLoading = false;
  let bridgesDirty = false;
  let bridgeForm = { name: "", platform: "n8n", botId: "", allowlist: "", requireApproval: true };

  const door3Focused = () => !!host?.querySelector?.(".vb-door-stack input:focus, .vb-door-stack textarea:focus, .vb-door-stack select:focus");

  async function loadBridges(force = false) {
    if (bridgesLoading) { bridgesDirty = true; return; }
    bridgesLoading = true;
    try {
      const [br, st] = await Promise.all([
        MB.api("GET", "/api/bridges"),
        startersData ? Promise.resolve(startersData) : MB.api("GET", "/api/blueprints/starters").catch(() => ({ starters: [] })),
      ]);
      bridgesData = br;
      startersData = st;
      bridgeErr = "";
    } catch (err) {
      bridgeErr = fail(err);
    } finally {
      bridgesLoading = false;
    }
    if (!force && door3Focused()) { bridgesDirty = true; return; }
    bridgesDirty = false;
    const ta = host?.querySelector?.("[data-bp-import-text]");
    if (ta && ta.value) bpImportText = ta.value;
    draw();
  }

  function dlBlob(name, mime, text) {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([text], { type: mime }));
    a.download = name;
    document.body.appendChild(a);
    a.click();
    setTimeout(() => { URL.revokeObjectURL(a.href); a.remove(); }, 100);
  }

  async function copyVal(text) {
    try {
      await navigator.clipboard.writeText(text);
      MB.toast?.(t("bridgeCopied"));
    } catch {
      MB.toast?.(t("wrong"), { kind: "error" });
    }
  }

  function renderDoor3() {
    const bots = MB.bots?.() || [];
    if (!bridgeForm.botId && bots.length) bridgeForm.botId = bots[0].id;
    if (!bpBotId && bots.length) bpBotId = bots[0].id;
    const botSelect = (val, attr) => `<select class="mb-input" ${attr}>${bots.map((b) => `<option value="${esc(b.id)}"${b.id === val ? " selected" : ""}>${esc(b.name)}</option>`).join("")}</select>`;
    const bridges = bridgesData?.bridges || [];
    const runs = bridgesData?.runs || [];
    const starters = startersData?.starters || [];
    const origin = (typeof location !== "undefined" && location.origin) ? location.origin : "";
    const secretBox = newBridgeSecret ? `<div class="vb-br-secret" role="status">
      <strong>${esc(t("bridgeCreated"))}</strong>
      <div class="vb-br-kv"><span>${esc(t("bridgeEndpoint"))}</span><button type="button" class="mb-btn sm" data-copy-val="${esc(origin + newBridgeSecret.path)}">${esc(t("bridgeCopy"))}</button></div>
      <code data-bridge-endpoint>${esc(origin + newBridgeSecret.path)}</code>
      <div class="vb-br-kv"><span>${esc(t("bridgeSecretLabel"))}</span><button type="button" class="mb-btn sm" data-copy-val="${esc(newBridgeSecret.secret)}">${esc(t("bridgeCopy"))}</button></div>
      <code data-bridge-secret>${esc(newBridgeSecret.secret)}</code>
    </div>` : "";
    const bridgeRows = bridges.length
      ? bridges.map((b) => `<div class="vb-br-item" data-bridge-id="${esc(b.id)}"><div class="vb-br-meta"><div class="vb-br-title">${esc(b.name)} <span class="ap-flag">${esc(b.platform.toUpperCase())}</span> <span class="ap-flag">${esc(t(b.enabled ? "bridgeActive" : "bridgePaused"))}</span></div>
        <div class="vb-br-sub">${esc(b.path)}</div></div>
        <div class="vb-br-acts"><button type="button" class="mb-btn sm" data-bridge-toggle="${esc(b.id)}" data-enabled="${b.enabled ? "1" : "0"}">${esc(t(b.enabled ? "bridgePause" : "bridgeResume"))}</button>
        <button type="button" class="mb-btn sm" data-bridge-del="${esc(b.id)}">${esc(t("bridgeDelete"))}</button></div></div>`).join("")
      : `<p class="mb-hint">${esc(t("bridgeNone"))}</p>`;
    const runRows = runs.length
      ? runs.slice(0, 8).map((r) => {
          const decLabel = r.decision ? (t("dec_" + r.decision) || r.decision) : "";
          return `<div class="vb-br-item"><div class="vb-br-meta"><div class="vb-br-title">${esc(r.title)}</div>
        <div class="vb-br-sub">${esc(t("status_" + r.status) || r.status)}${decLabel ? ` · ${esc(decLabel)}` : ""}</div></div>
        ${r.status === "awaiting_approval" ? `<div class="vb-br-acts"><button type="button" class="mb-btn primary sm" data-open-today>${esc(t("runsOpenToday"))}</button></div>` : ""}</div>`;
        }).join("")
      : `<p class="mb-hint">${esc(t("runsNone"))}</p>`;
    const starterRows = starters.map((s) => `<div class="vb-br-item"><div class="vb-br-meta"><div class="vb-br-title">${esc(s.name)}</div><div class="vb-br-sub">${esc(s.about)}</div></div>
      <div class="vb-br-acts"><button type="button" class="mb-btn sm" data-starter-copy="${esc(s.id)}">${esc(t("starterCopy"))}</button>
      <button type="button" class="mb-btn sm" data-starter-dl="${esc(s.id)}">${esc(t("starterDownload"))}</button></div></div>`).join("");

    return `<div class="vb-door-stack">
      ${bridgeErr ? `<p class="st-error" role="alert">${esc(bridgeErr)}</p>` : ""}
      <section class="vb-door-card">
        <h5>${esc(t("door3Title"))}</h5><p>${esc(t("door3Sub"))}</p>
        <form class="vb-br-form" data-bridge-form>
          <label class="vb-br-full">${esc(t("bridgeName"))}<input type="text" class="mb-input" data-bf="name" value="${esc(bridgeForm.name)}" placeholder="${esc(t("bridgeNamePh"))}" maxlength="80" /></label>
          <label>${esc(t("bridgePlatform"))}<select class="mb-input" data-bf="platform">${["n8n", "make", "zapier", "webhook"].map((p) => `<option value="${p}"${bridgeForm.platform === p ? " selected" : ""}>${p === "webhook" ? esc(t("bridgeCustom")) : p === "n8n" ? "n8n" : p[0].toUpperCase() + p.slice(1)}</option>`).join("")}</select></label>
          <label>${esc(t("bridgeBot"))}${botSelect(bridgeForm.botId, 'data-bf="botId"')}</label>
          <label class="vb-br-full">${esc(t("bridgeAllow"))}<input type="text" class="mb-input" data-bf="allowlist" value="${esc(bridgeForm.allowlist)}" placeholder="${esc(t("bridgeAllowPh"))}" /></label>
          <label class="vb-br-check vb-br-full"><input type="checkbox" data-bf="requireApproval"${bridgeForm.requireApproval ? " checked" : ""} /><span>${esc(t("bridgeReqApp"))}</span></label>
          <div class="vb-br-full"><button type="submit" class="mb-btn primary sm" data-bridge-submit>${esc(t("bridgeCreate"))}</button></div>
        </form>
        ${secretBox}
        <div class="vb-br-list">${bridgesData ? bridgeRows : `<p class="mb-hint">${esc(t("bpLoading"))}</p>`}</div>
      </section>
      <section class="vb-door-card"><h5>${esc(t("runsTitle"))}</h5><div class="vb-br-list">${runRows}</div></section>
      <section class="vb-door-card"><h5>${esc(t("startersTitle"))}</h5><p>${esc(t("startersSub"))}</p><div class="vb-br-list">${starterRows}</div></section>
      <section class="vb-door-card">
        <h5>${esc(t("bpTitle"))}</h5><p>${esc(t("bpSub"))}</p>
        <div class="vb-bp-row">
          <label>${esc(t("bpChooseBot"))}${botSelect(bpBotId, "data-bp-bot")}</label>
          <button type="button" class="mb-btn sm" data-bp-export="json">${esc(t("bpExportJson"))}</button>
          <button type="button" class="mb-btn sm" data-bp-export="md">${esc(t("bpExportMd"))}</button>
        </div>
        <label class="mb-hint">${esc(t("bpImportLabel"))}</label>
        <textarea class="vb-bp-area" data-bp-import-text placeholder="${esc(t("bpImportPh"))}">${esc(bpImportText)}</textarea>
        <div class="vb-br-acts" style="margin-top:8px;"><button type="button" class="mb-btn primary sm" data-bp-import-go>${esc(t("bpImportBtn"))}</button></div>
        ${bpStatus ? `<div class="vb-bp-status" role="status" data-bp-status>${esc(bpStatus)}</div>` : ""}
      </section>
    </div>`;
  }

  const stdioServer = (id) => (stdioData?.servers || []).find((s) => s.id === id) || null;
  const isStdioItem = (p) => !!(p && typeof p.url === "string" && p.url.startsWith("stdio://"));
  function splitArgs(str) {
    const out = [], re = /"([^"]*)"|'([^']*)'|(\S+)/g; let m;
    while ((m = re.exec(String(str || "")))) out.push(m[1] ?? m[2] ?? m[3]);
    return out;
  }

  async function loadStdio() {
    try { stdioData = await MB.api("GET", "/api/mcp-stdio/catalog"); } catch { /* older server */ }
  }

  async function load() {
    try {
      const [pl, sc] = await Promise.all([
        MB.api("GET", "/api/plugins"),
        MB.api("GET", "/api/mcp-stdio/catalog").catch(() => null),
      ]);
      data = pl;
      if (sc) stdioData = sc;
      error = "";
    } catch (err) { error = fail(err); }
    draw();
  }

  async function act(fn, ok) {
    if (busy) return;
    busy = true;
    try {
      const r = await fn();
      if (r && r.catalog) data = r; else if (r && r.plugins && r.plugins.catalog) data = r.plugins;
      error = "";
      if (sheet) sheet.note = "";
      if (ok) MB.toast(ok);
    } catch (err) { if (sheet) sheet.note = fail(err); else error = fail(err); }
    busy = false;
    try { data = await MB.api("GET", "/api/plugins"); } catch { /* keep what we have */ }
    draw();
  }

  // Which catalogue app a plugin came from ("gmail-work" is Gmail), by its name.
  function base(p) {
    let best = null;
    for (const c of data.catalog) if ((p.id === c.id || p.id.startsWith(`${c.id}-`)) && p.name.startsWith(c.name) && (!best || c.name.length > best.name.length)) best = c;
    return best;
  }

  function mark(id, name, size = 40) {
    // Web search has no brand: it wears the same search glass as its sheet.
    if (id === "websearch") return `<span class="ap-mark letter ws-mark" style="--s:${size}px" aria-hidden="true"><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/></svg></span>`;
    // Voice, music and media wears a small waveform in the same line style.
    if (id === "media") return `<span class="ap-mark letter ws-mark" style="--s:${size}px" aria-hidden="true"><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.5v3"/></svg></span>`;
    const m = MARKS[id];
    if (!m) return `<span class="ap-mark letter" style="--s:${size}px" aria-hidden="true">${esc((name || "?").trim()[0] || "?").toUpperCase()}</span>`;
    const [hex, d, vb, rule] = m;
    const n = parseInt(hex, 16);
    const dark = (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) < 70;
    return `<span class="ap-mark ${dark ? "plain" : ""}" style="--s:${size}px;--m:#${hex}" aria-hidden="true"><svg viewBox="${vb || "0 0 24 24"}"><path d="${d}"${rule ? ` fill-rule="${rule}"` : ""}/></svg></span>`;
  }

  // Microsoft's app may be a public client (no secret), so its secret is optional.
  const ready = (app) => !app || !!(data[app]?.clientId && (data[app]?.secretSet || data[app]?.secretOptional));
  const isSoon = (c) => c.status === "soon" || c.soon === true;
  const lead = () => MB.bots()[0] || null;

  // How much setup an app takes, in a few words.
  function effortWords(c) {
    const e = c.effort || (c.app ? "guided" : c.auth === "key" ? "key" : "tap");
    if (e === "tap") return t("effTap");
    if (e === "key") return t("effKey");
    const m = Number(c.minutes);
    if (!m) return t("effGuided");
    return m >= 15 ? t("effSetup", { n: m }) : t("effMin", { n: m });
  }
  const groupOf = (c) => (GROUPS.includes(c.group) ? c.group : GROUP_OF[c.id] || "other");
  const isBuilder = (c) => c.pack === "builder";

  // Tiles: one per account. Google services with the same label are one account.
  function groups() {
    const out = [];
    const g = new Map();
    for (const p of data.plugins) {
      if (p.app === "google") {
        const key = `google:${p.label || ""}`;
        if (!g.has(key)) { const x = { key, google: true, label: p.label || "", items: [] }; g.set(key, x); out.push(x); }
        g.get(key).items.push(p);
      } else out.push({ key: p.id, items: [p] });
    }
    for (const x of out) {
      const p = x.items[0];
      const c = base(p);
      x.mark = x.google ? "google" : c?.id;
      x.cat = c;
      x.name = x.google ? `Google${x.label ? ` · ${x.label}` : ""}` : p.name;
      x.account = x.items.find((i) => i.account)?.account || "";
      x.connected = x.items.every((i) => i.connected);
      x.some = x.items.some((i) => i.connected);
      x.auth = p.auth;
      x.app = p.app || null;
      x.custom = x.items.some((i) => i.custom);
      x.paused = x.items.some((i) => i.paused);
      // Gmail signed in before Bots could archive, label and trash: it still works, one tap gives the new permission.
      x.reconnect = x.items.some((i) => i.needsReconnect);
      x.setup = !x.connected && (!ready(x.app) || (!data.keyReady && x.auth !== "none"));
      // A sign-in that was there and is gone (some service signed out, or it was connected once).
      x.expired = !x.connected && (x.some || x.items.some((i) => i.connectedAt));
      x.svc = (id) => x.items.find((i) => base(i)?.id === id);
    }
    return out.sort((a, b) => (b.connected - a.connected) || (b.some - a.some));
  }

  // Added apps in one order: connected first, then the ones that need you (setup missing, sign-in gone, paused), then the rest.
  function mineList() {
    const mine = groups();
    const rank = (x) => (x.paused ? 1 : x.connected ? 0 : x.setup || x.expired ? 1 : 2);
    return mine.map((x, i) => [x, i]).sort((a, b) => rank(a[0]) - rank(b[0]) || a[1] - b[1]).map((a) => a[0]);
  }

  // The catalogue left to add (available now): Google once (for another account), then each app not added yet.
  function more() {
    const added = new Set(data.plugins.map((p) => base(p)?.id).filter(Boolean));
    const gc = data.catalog.find((c) => c.app === "google" && c.id !== "google") || data.catalog.find((c) => c.app === "google") || {};
    const list = [{ key: "new:google", google: true, cat: { ...gc, id: "google", name: "Google" }, name: "Google", mark: "google", app: "google", group: groupOf({ ...gc, id: "google" }), setup: !ready("google") || !data.keyReady, rank: Number(gc.rank) || 0 }];
    data.catalog.forEach((c, i) => {
      if (c.app === "google" || added.has(c.id) || isSoon(c)) return;
      list.push({ key: `new:${c.id}`, cat: c, name: c.name, mark: c.id, app: c.app || null, auth: c.auth, group: groupOf(c), builder: isBuilder(c), setup: !ready(c.app) || (!data.keyReady && c.auth !== "none"), rank: Number(c.rank) || 0, order: i });
    });
    return list;
  }
  const soonList = () => {
    const added = new Set(data.plugins.map((p) => base(p)?.id).filter(Boolean));
    return data.catalog.filter((c) => isSoon(c) && !added.has(c.id)).sort((a, b) => (Number(a.rank) || 1e6) - (Number(b.rank) || 1e6));
  };

  const minis = (x) => GOOGLE.map(([id, name]) => {
    const p = x.svc ? x.svc(id) : null;
    if (x.svc && !p) return "";
    return `<span class="ap-mini ${p?.connected ? "on" : ""}" title="${esc(name)}${p ? (p.connected ? t("svcConn") : t("svcNot")) : ""}">${mark(id, name, 20)}</span>`;
  }).join("");

  // A Bot's level on an account ("" = Off), from the first service's access (the sheet sets them together).
  function levelOf(x, botId) {
    const a = x.items[0].access || {};
    const l = botId === "*" ? a["*"] || "" : a[botId] || a["*"] || "";
    return l === "none" ? "" : l;
  }

  const LV = { read: 1, draft: 2, change: 3 };
  // "read" or "draft" while the lead Bot is the only one with access and the level is what a new connection of that kind starts at
  // (Read and draft for a catalogue app, Read only for one added by address); otherwise "". Read from the access itself, so it holds on every device.
  function startLevel(x) {
    const b = lead();
    if (!b) return "";
    const on = Object.entries(x.items[0].access || {}).filter(([, l]) => LV[l]);
    if (on.length !== 1 || on[0][0] !== b.id) return "";
    return on[0][1] === (x.custom ? "read" : "draft") ? on[0][1] : "";
  }
  const usersOf = (x) => MB.bots().map((b) => [b, levelOf(x, b.id)]).filter(([, l]) => LV[l]);

  // Sheet header state (the tile has its own).
  function state(x) {
    if (x.paused) return `<span class="ap-need">${esc(t("paused"))}</span>`;
    if (x.connected) return `<span class="ap-ok">${esc(t("connected"))}</span>`;
    if (x.setup) return `<span class="ap-need">${esc(t("needsSetup"))}</span>`;
    return "";
  }

  // The tile's own tint: the app's brand colour (a near-black one gets the mockup's grey).
  function tint(id) {
    const m = MARKS[id];
    if (!m) return "#8a8f98";
    const n = parseInt(m[0], 16);
    return (0.299 * (n >> 16) + 0.587 * ((n >> 8) & 255) + 0.114 * (n & 255)) < 70 ? "#8a8f98" : `#${m[0]}`;
  }

  // The words under a row's name: the account, else the label or the host of its address.
  function line(x) {
    if (x.google) return x.account || "";
    if (x.account) return `${x.label ? `${x.label} · ` : ""}${x.account}`;
    if (x.label) return x.label;
    if (x.items && isStdioItem(x.items[0])) return t("stdioLocalHost");
    if (x.items && !x.cat) { try { return new URL(x.items[0].url).host; } catch { return ""; } }
    return "";
  }
  const host_of = (x) => {
    if (x.items && isStdioItem(x.items[0])) return t("stdioLocalHost");
    try { return new URL(x.items[0].url).host; } catch { return ""; }
  };

  // The state words on a row. Amber only where something is missing for an app that is already added.
  function stateOf(x) {
    if (x.paused) return [t("paused"), "warn"];
    if (x.connected) return [t("on"), "ok"];
    if (x.setup) return [t("needsSetup"), "warn"];
    if (x.expired) return [t("signAgain"), "warn"];
    if (x.auth === "none") return [t("noKeyYet"), ""]; // built-in apps (Web search): a key is what is missing
    return [t("notSignedIn"), ""];
  }

  // An app that is already added: one tight row (mark, name, label, state).
  function row(x) {
    const [st, tone] = stateOf(x);
    const search = `${x.name} ${line(x)}`.toLowerCase();
    return `<button type="button" class="ap-line ${x.connected && !x.paused ? "on" : "off"}" data-open="${esc(x.key)}" data-q="${esc(search)}" style="--m:${tint(x.mark)}">${mark(x.mark, x.name, 32)}
      <span class="ap-lt"><span class="ap-name">${esc(x.name)}</span>${x.label ? `<span class="ap-small">${esc(x.label)}</span>` : ""}${x.custom ? `<span class="ap-small ap-flagline"><span class="ap-flag">${esc(t("notReviewed"))}</span></span>` : ""}${x.reconnect ? `<span class="ap-small ap-reconnect">${esc(t("reconnectChange"))}</span>` : ""}</span>
      <span class="ap-ls ${tone}">${esc(st)}</span></button>`;
  }

  // An app not added yet: a small tile with how much setup it takes. A tap opens its sheet.
  function tile(x, i) {
    const own = x.key === "address", loc = x.key === "stdio";
    const head = own ? `<span class="ap-mark letter add" style="--s:28px" aria-hidden="true">+</span>`
      : loc ? `<span class="ap-mark letter add" style="--s:28px" aria-hidden="true">&gt;_</span>`
      : mark(x.mark, x.name, 28);
    const sub = own ? t("addAnotherSub") : loc ? t("stdioSub") : x.mark === "github" ? t("effGh") : effortWords(x.cat || x);
    const lock = (own || loc) && locked();
    const fresh = !own && !loc && !x.builder && x.cat?.untested === true;
    const tag = x.builder ? t("builder") : lock ? t("pro") : fresh ? t("newTag") : "";
    const label = own ? t("addAnother") : loc ? t("stdioTile") : x.google && data.plugins.some((p) => p.app === "google") ? t("anotherGoogle") : x.name;
    const search = `${x.name} ${own ? "address mcp connector other custom dirección conector otra" : loc ? "local stdio mcp command npx uvx python node servidor local" : ""}`.toLowerCase();
    return `<button type="button" class="ap-tile sm${own || loc ? " add" : ""}" data-open="${esc(x.key)}" data-q="${esc(search)}" style="--m:${own || loc ? "#8a8f98" : tint(x.mark)};--i:${Math.min(i, 10)}">${head}<span class="ap-name">${esc(label)}</span><span class="ap-small">${esc(sub)}</span>${tag ? `<span class="ap-tag${fresh ? " quiet" : ""}">${esc(tag)}</span>` : ""}</button>`;
  }

  // Coming next: one quiet line of names; each name is a small quiet button that tells the server you want it.
  function soonItem(c) {
    const on = isNoted(c.id);
    return `<button type="button" class="ap-link ap-soonbtn${on ? " noted" : ""}" data-soon="${esc(c.id)}" data-name="${esc(c.name)}" aria-label="${esc(t("soonLabel", { name: c.name }))}" aria-pressed="${on}">${esc(on ? `${c.name} · ${t("noted")}` : c.name)}</button>`;
  }

  function gotoGithub() {
    const sec = document.getElementById("atab-github");
    if (!sec) return;
    sec.hidden = false;
    sec.scrollIntoView({ block: "start", behavior: "smooth" });
    sec.classList.remove("ap-pulse"); void sec.offsetWidth; sec.classList.add("ap-pulse");
  }

  // Hides what the search box does not match, and any heading left with no tile. Works in place, so typing never redraws the page or loses the caret.
  function applyFilter() {
    if (!host) return;
    const q = query.trim().toLowerCase();
    let shown = 0;
    host.querySelectorAll("[data-q]").forEach((n) => {
      const hit = !q || n.dataset.q.includes(q);
      n.hidden = !hit;
      if (hit && n.classList.contains("ap-tile") && !n.classList.contains("add")) shown++;
      if (hit && n.classList.contains("ap-line")) shown++;
    });
    host.querySelectorAll(".ap-grp").forEach((g) => { g.hidden = !!q && !g.querySelector("[data-q]:not([hidden])"); });
    const top = host.querySelector(".ap-sec-top");
    if (top) top.hidden = !!q && !top.querySelector("[data-q]:not([hidden])");
    const soonLine = host.querySelector(".ap-soonline");
    if (soonLine) soonLine.hidden = !!q;
    const none = host.querySelector(".ap-none");
    if (none) none.hidden = !(q && !shown);
    // The GitHub sign-in card sits below in this window: no point showing it while a search found nothing.
    const gh = document.getElementById("atab-github");
    if (gh) gh.hidden = !!q && !shown;
  }

  function draw() {
    const legend = document.getElementById("apps-legend");
    if (!host) return;
    if (!data) {
      if (legend) legend.hidden = true;
      host.innerHTML = error ? `<div class="mb-empty"><div class="t">${esc(t("didntLoad"))}</div><div class="s">${esc(error)}</div></div>` : `<div class="mb-empty"><div class="s">${esc(t("loading"))}</div></div>`;
      return;
    }
    const mine = mineList();
    const err = error ? `<p class="st-error" role="alert">${esc(error)}</p>` : "";
    // One plain line and one button, only while it is the next step: no key yet and nothing connected.
    const first1 = lead();
    const noKey = data.keyReady || !first1 || mine.some((x) => x.connected) ? "" : `<div class="ap-warn" role="status"><span>${esc(t("noKey", { bot: first1.name }))}</span><button type="button" class="mb-btn sm" data-askbot="${esc(first1.id)}">${esc(t("askSetupBtn", { bot: first1.name }))}</button></div>`;
    // The legend of level dots shows only while a row shows them.
    if (legend) legend.hidden = true;
    const first = !host.querySelector(".ap-grid");
    const searchEl = host.querySelector(".ap-search");
    const hadFocus = !!searchEl && document.activeElement === searchEl;
    const rest = more();
    const byGroup = new Map();
    for (const x of rest) { const k = x.group; if (!byGroup.has(k)) byGroup.set(k, []); byGroup.get(k).push(x); }
    let n = 0;
    const grp = (id, label, tiles) => `<section class="ap-grp" aria-label="${esc(label)}"><h4 class="ap-h ap-gh">${esc(label)}</h4><div class="ap-grid">${tiles}</div></section>`;
    const sections = [...GROUPS, "other"].filter((g) => byGroup.get(g)?.length).map((g) => {
      const list = byGroup.get(g).map((x, i) => [x, i]).sort((a, b) => (a[0].rank || 1e6) - (b[0].rank || 1e6) || a[1] - b[1]).map((a) => a[0]);
      return grp(g, t(`g_${g}`), list.map((x) => tile(x, n++)).join(""));
    }).join("");
    const own = grp("mine", t(mine.length ? "g_mine" : "g_own"), tile({ key: "address", name: t("addAnother") }, n++) + tile({ key: "stdio", name: t("stdioTile") }, n++));
    const soon = soonList();
    const soonSec = soon.length ? `<p class="ap-soonline"><span class="ap-soonlead">${esc(t("g_soon"))}.</span> <span class="ap-tellme">${esc(t("tellMeWhen"))}</span> ${soon.map(soonItem).join(" ")}</p>` : "";
    // A noted app that has since become available and is not added: one line at the top that opens its sheet.
    const addedIds = new Set(data.plugins.map((p) => base(p)?.id).filter(Boolean));
    const ready = data.catalog.filter((c) => !isSoon(c) && c.status === "available" && !addedIds.has(c.id) && isNoted(c.id));
    const readyLines = ready.map((c) => `<button type="button" class="ap-ready" data-open="${esc(c.app === "google" ? "new:google" : `new:${c.id}`)}">${esc(t("readyToAdd", { name: c.name }))}</button>`).join("");
    const doors = [["all", t("doorAll")], ["door1", t("door1")], ["door2", t("door2")], ["door3", t("door3")]];
    const doorTabs = `<div class="vb-door-tabs" role="tablist" aria-label="${esc(t("doorTabsAria"))}">${doors.map(([k, lbl]) => `<button type="button" role="tab" aria-selected="${door === k}" class="vb-door-tab${door === k ? " on" : ""}" data-door="${k}">${esc(lbl)}</button>`).join("")}</div>`;
    const canPlanBots = MB.bots().filter((b) => {
      const p = MB.provider?.(b.provider) || MB.providers?.().find((x) => !x.usesKey && x.harness === b.harness);
      return (!p || !p.usesKey) && ["claude", "codex", "agy"].includes(b.harness);
    });
    const hasAgyBot = MB.bots().some((b) => b.harness === "agy");
    const door2Body = `<section class="vb-door-card"><h5>${esc(t("door2Title"))}</h5><p>${esc(t("door2Sub"))}</p>${canPlanBots.length
      ? `<div class="ap-door-bots">${canPlanBots.map((b) => `<div class="ap-door-bot"><div class="ap-door-bothead">${MB.avatarP(b, 24, { identity: true })}<span>${esc(b.name)}</span></div><div data-inherit="${esc(b.id)}"></div></div>`).join("")}</div>`
      : `<p class="mb-hint">${esc(t("door2Empty"))}</p>`}${hasAgyBot ? `<div data-inherit-agy></div>` : ""}</section>`;
    const door3Body = door === "door3" ? renderDoor3() : "";
    const catalogSec = `<section class="ap-sec-rest" aria-label="${esc(t("addAnApp"))}"><div class="ap-resthead"><h4 class="ap-h">${esc(t("addAnApp"))} <span class="ap-count">${rest.length}</span></h4>
        <input type="search" class="mb-input ap-search" placeholder="${esc(t("searchApps"))}" aria-label="${esc(t("searchApps"))}" autocomplete="off" spellcheck="false" value="${esc(query)}" /></div>
        <div class="ap-groups">${sections}${own}</div>${soonSec}
        <p class="ap-none" role="status" hidden>${esc(t("notHere"))} <button type="button" class="ap-link" data-addr>${esc(t("addByAddr"))}</button></p></section>`;
    const showDoor1Cards = door !== "door2" && door !== "door3";
    const mainArea = door === "door2" ? door2Body : door === "door3" ? door3Body : catalogSec;
    host.innerHTML = `<div class="ap${first ? " ap-first" : ""}">${noKey}${err}${readyLines}${doorTabs}
      ${mine.length && showDoor1Cards ? `<section class="ap-sec-top" aria-label="${esc(t("yourApps"))}"><h4 class="ap-h">${esc(t("yourApps"))} <span class="ap-count">${mine.length}</span></h4><div class="ap-list">${mine.map(row).join("")}</div></section>` : ""}
      ${showDoor1Cards ? `<section class="ap-ih" data-inherit-card hidden></section>` : ""}${mainArea}</div>`;
    applyFilter();
    if (hadFocus) { const s = host.querySelector(".ap-search"); s.focus(); s.setSelectionRange(s.value.length, s.value.length); }
    host.querySelectorAll("[data-inherit]").forEach((box) => MB.inheritMount?.(box));
    host.querySelectorAll("[data-inherit-agy]").forEach((el) => MB.inheritAgyMount?.(el));
    if (showDoor1Cards) {
      // The question about apps from the AI account (features/inherit.js) and the "Email and calendar" card (features/mail.js) sit under "Your apps".
      MB.inheritCard?.(host.querySelector(".ap-ih"));
      MB.mailCard?.(host, data, { reload: load, open: (k) => openSheet(k, null), addOne, signIn, steps });
    }
    if (sheet) drawSheet();
  }

  // The sheet

  function find(key) {
    if (key === "address") return { key, name: t("addAnother"), address: true };
    if (key === "stdio") return { key, name: t("stdioTile"), stdioNew: true };
    return groups().find((x) => x.key === key) || more().find((x) => x.key === key) || null;
  }

  function openSheet(key, ret) {
    closeSheet(false);
    const el = document.createElement("div");
    el.className = "modal-backdrop ap-back";
    el.innerHTML = `<div class="modal ap-sheet" tabindex="-1" role="dialog" aria-modal="true" aria-labelledby="ap-title"></div>`;
    document.body.appendChild(el);
    sheet = { key, ret: ret || document.activeElement, el, note: "" };
    // An added app still at exactly what a new connection starts with (lead Bot only) leads with the Bot choice.
    const x0 = find(key);
    if (x0 && x0.items && x0.some && startLevel(x0) && !x0.items.some((i) => chosenIds().includes(i.id))) sheet.lead = true;
    el.addEventListener("mousedown", (e) => { if (e.target === el) closeSheet(); });
    // On window, capturing, so it runs before the Apps window's own keys (Escape closes this sheet first).
    sheet.keys = (e) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); return closeSheet(); }
      if (e.key !== "Tab") return;
      e.stopPropagation();
      const f = [...el.querySelectorAll("button, input, select, summary, a[href]")].filter((x) => !x.disabled && x.offsetParent);
      if (!f.length) return;
      if (e.shiftKey && document.activeElement === f[0]) { e.preventDefault(); f[f.length - 1].focus(); }
      else if (!e.shiftKey && document.activeElement === f[f.length - 1]) { e.preventDefault(); f[0].focus(); }
      else if (!el.contains(document.activeElement)) { e.preventDefault(); f[0].focus(); }
    };
    addEventListener("keydown", sheet.keys, true);
    wireSheet(el);
    drawSheet();
    (el.querySelector("[data-first]") || el.querySelector(".modal-close")).focus();
  }

  function closeSheet(back = true) {
    if (!sheet) return;
    const { el, ret, key } = sheet;
    removeEventListener("keydown", sheet.keys, true);
    sheet = null;
    el.remove();
    if (!back) return;
    const tl = host?.querySelector(`[data-open="${CSS.escape(key)}"]`) || ret;
    tl?.focus?.();
  }

  const seg = (keys, who, cur) => `<div class="mb-seg ap-seg" role="radiogroup" aria-label="${esc(t("access"))}">${levels().map(([v, w]) =>
    `<button type="button" role="radio" aria-checked="${v === cur}" class="${v === cur ? "on" : ""}" data-level="${v}" data-who="${esc(who)}" data-keys="${esc(keys)}">${esc(w)}</button>`).join("")}</div>`;

  // Which Bots may use it. With `first` it is the step that leads the sheet right after connecting.
  function whoCan(x, first) {
    const ids = x.items.map((i) => i.id).join(" ");
    const rows = MB.bots().map((b) => `<div class="ap-row ap-bot"><span class="ap-who">${MB.avatarP(b, 24, { identity: true })}<span class="st-cut">${esc(b.name)}</span></span>${seg(ids, b.id, levelOf(x, b.id))}</div>`).join("");
    const nb = levelOf(x, "*");
    return `<section class="ap-sec${first ? " ap-lead" : ""}"><h4 class="ap-h">${esc(first ? t("whichBots") : t("whoCan"))} <span class="s-hint">${esc(t("levelHelp"))}</span></h4>${first ? `<p class="mb-hint ap-lh">${esc(t(x.custom ? "whichHintRead" : "whichHint"))}</p>` : ""}${rows}
      <div class="ap-row ap-bot"><span class="ap-who"><span class="ap-nb" aria-hidden="true">+</span><span>${esc(t("newBots"))}</span></span>${seg(ids, "*", nb)}</div></section>`;
  }

  const redirect = () => `${location.origin}/oauth/callback`;
  const steps = (app) => MB.appSteps?.[app]?.({ redirect: redirect(), product: MB.product || "" }) || t(app === "google" ? "stepsGoogle" : app === "slack" ? "stepsSlack" : "stepsOther", { product: esc(MB.product || ""), redirect: esc(redirect()) });

  const keyForm = (app) => {
    const k = data[app];
    return `<form class="ap-form" data-app="${esc(app)}">
        <label class="mb-field">${esc(t("clientId"))}<input name="id" value="${esc(k?.clientId || "")}" autocomplete="off" /></label>
        <label class="mb-field">${esc(t("clientSecret"))}<input name="secret" type="password" autocomplete="off" placeholder="${k?.secretSet ? esc(t("savedPaste")) : ""}" /></label>
        <div class="ap-acts"><button class="mb-btn primary sm">${esc(t("save"))}</button><details class="ap-how"><summary>${esc(t("howGet"))}</summary>${steps(app)}</details></div>
      </form>`;
  };

  // Guided apps. Not set up: a plain card that asks the lead Bot, and the old key form folded under "Do it by hand".
  function setup(app) {
    if (!app) return "";
    const name = appName(app);
    if (ready(app) && sheet.change !== "app") return `<section class="ap-sec"><div class="ap-row"><span class="grow">${esc(t("appKey", { app: name }))} <span class="ap-quiet-i">· ${esc(t("keySet"))}</span></span><button type="button" class="mb-btn ghost sm" data-change="app">${esc(t("changeBtn"))}</button></div></section>`;
    if (ready(app)) return `<section class="ap-sec ap-setup"><h4 class="ap-h">${esc(t("appKey", { app: name }))}</h4>${keyForm(app)}</section>`;
    const b = lead();
    const card = `<div class="ap-guide"><p>${esc(t("guideText", { app: name }))}</p>${b ? `<button type="button" class="mb-btn primary" data-guide="${esc(app)}">${esc(t("guideBtn", { bot: b.name }))}</button>` : `<p class="mb-hint">${esc(t("guideNoBot"))}</p>`}</div>`;
    return `<section class="ap-sec ap-setup">${card}<details class="more ap-hand" ${sheet.hand ? "open" : ""}><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>${esc(t("byHand"))}</span></summary><div class="more-b">${keyForm(app)}</div></details></section>`;
  }

  // One plain line for an app few people have tried.
  const newLine = (x) => (x.cat?.untested === true ? `<p class="ap-new">${esc(t("newLine"))}</p>` : "");

  function services(x) {
    return `<section class="ap-sec"><h4 class="ap-h">${esc(t("services"))}</h4>${GOOGLE.map(([id, name]) => {
      const p = x.svc(id);
      const right = !p ? `<button type="button" class="mb-btn ghost sm" data-addsvc="${id}">${esc(t("add"))}</button>`
        : `${p.connected ? `<span class="ap-ok">${esc(t("connected"))}</span>` : `<span class="ap-off">${esc(t("notSignedIn"))}</span>`}<button type="button" class="icon-btn ap-x" data-rmsvc="${esc(p.id)}" title="${esc(t("removeX", { name }))}" aria-label="${esc(t("removeX", { name }))}">${X}</button>`;
      return `<div class="ap-row ap-svc ${p ? "" : "dim"}">${mark(id, name, 24)}<span class="grow">${esc(name)}</span>${right}</div>`;
    }).join("")}</section>`;
  }

  function keyField(x, id) {
    const on = x.connected && sheet.change !== "key";
    if (on) return `<section class="ap-sec"><div class="ap-row"><span class="grow">${esc(t("keyH"))} <span class="ap-quiet-i">· ${esc(t("keySet"))}</span></span><button type="button" class="mb-btn ghost sm" data-change="key">${esc(t("changeBtn"))}</button></div></section>`;
    const note = x.cat?.note || x.items?.[0]?.note || "";
    // PostHog needs its project id and where it lives (us or eu) next to the key.
    const ph = /^posthog(-|$)/.test(x.cat?.id || x.items?.[0]?.id || "");
    const phFields = ph ? `<label class="mb-field">${esc(t("phId"))}<input name="project_id" inputmode="numeric" maxlength="12" placeholder="12345" autocomplete="off" aria-label="${esc(t("phId"))}" /></label>
      <label class="mb-field">${esc(t("phWhere"))}<select name="host" aria-label="${esc(t("phHost"))}"><option value="us">${esc(t("phUs"))}</option><option value="eu">${esc(t("phEu"))}</option></select></label>` : "";
    return `<section class="ap-sec"><h4 class="ap-h">${esc(t("keyH"))}</h4><form class="ap-form ap-keyf" data-key="${esc(id || "")}">
      ${phFields}<label class="mb-field">${note ? `<span class="s-hint">${esc(note)}</span>` : ""}<input name="key" type="password" autocomplete="off" placeholder="${esc(t("keyPlaceholder"))}" aria-label="${esc(t("keyFor", { name: x.name }))}" data-first /></label>
      <div class="ap-acts"><button class="mb-btn primary sm">${esc(t("saveKey"))}</button></div></form></section>`;
  }

  function newGoogle() {
    return `<section class="ap-sec"><form class="ap-form" data-newgoogle>
      <label class="mb-field">${esc(t("whichAccount"))}<input name="label" maxlength="30" placeholder="${esc(t("labelPh"))}" autocomplete="off" ${ready("google") ? "data-first" : ""} /></label>
      <div class="ap-pick">${GOOGLE.map(([id, name]) => `<label class="ap-opt"><input type="checkbox" name="svc" value="${id}" ${GOOGLE_START.includes(id) ? "checked" : ""} />${mark(id, name, 20)}<span>${esc(name)}</span></label>`).join("")}</div>
      <div class="ap-acts"><button class="mb-btn primary" ${ready("google") && data.keyReady ? "" : "disabled"}>${esc(t("connectX", { name: "Google" }))}</button></div></form></section>`;
  }

  function stdioForm() {
    const bots = MB.bots();
    const sel = `<select name="bot" class="mb-input ap-botsel">${bots.map((b) => `<option value="${esc(b.id)}">${esc(b.name)}</option>`).join("")}</select>`;
    const presets = stdioData?.presets || [];
    const presetHtml = presets.length
      ? `<div class="ap-h">${esc(t("stdioPresets"))}</div><div class="vb-presets">${presets.map((p) => `<button type="button" class="vb-preset${sheet?.stdioPreset === p.id ? " on" : ""}" data-stdio-preset="${esc(p.id)}">${esc(p.name)}</button>`).join("")}</div>`
      : "";
    const cmds = ["npx", "uvx", "node", "python3", "python", "docker"];
    const envRows = (sheet?.envRows && sheet.envRows.length) ? sheet.envRows : [{ k: "", v: "" }];
    return `<section class="ap-sec">${presetHtml}<form class="ap-form ap-addr" data-stdioform>
      <label class="mb-field">${esc(t("nameLabel"))}<input name="name" maxlength="80" placeholder="Filesystem" autocomplete="off" data-first /></label>
      <label class="mb-field">${esc(t("stdioCmd"))}<select name="command" class="mb-input">${cmds.map((c) => `<option value="${c}">${c}</option>`).join("")}</select></label>
      <label class="mb-field">${esc(t("stdioArgs"))}<input name="args" placeholder="-y @modelcontextprotocol/server-filesystem ." autocomplete="off" spellcheck="false" /></label>
      <div class="mb-field"><span>${esc(t("stdioEnv"))}</span>
        <div class="vb-env-list">${envRows.map((row, idx) => `<div class="vb-env-row"><input class="mb-input" name="env_k_${idx}" value="${esc(row.k)}" placeholder="${esc(t("stdioEnvKey"))}" autocomplete="off" spellcheck="false" /><input class="mb-input" type="password" name="env_v_${idx}" value="${esc(row.v)}" placeholder="${esc(t("stdioEnvVal"))}" autocomplete="off" /></div>`).join("")}</div>
        <button type="button" class="ap-link" data-stdio-addenv>${esc(t("stdioAddEnv"))}</button>
      </div>
      ${stdioData && !stdioData.pluginsKeyReady ? `<p class="mb-hint">${esc(t("stdioNoKey"))}</p>` : ""}
      ${bots.length ? `<label class="mb-field ap-botline">${esc(t("whoMay"))}${sel}</label><p class="mb-hint ap-botnote">${esc(t("whoNote"))}</p>` : ""}
      <div class="ap-acts"><button type="submit" class="mb-btn primary">${esc(t("add"))}</button></div>
      <p class="mb-hint ap-fine">${esc(t("stdioSheetSub"))} ${MB.learn("")}</p></form></section>`;
  }

  function stdioSection(x) {
    const id = x.items[0].id;
    const spec = stdioServer(id);
    const cmdLine = spec ? `${spec.command} ${(spec.args || []).join(" ")}`.trim() : t("stdioLocalHost");
    const envKeys = spec?.envKeys?.length ? `<div class="ap-quiet">${esc(spec.envKeys.join(", "))}</div>` : "";
    const testRes = sheet?.stdioTest && sheet.stdioTest.id === id ? sheet.stdioTest : null;
    const toolsHtml = testRes
      ? testRes.ok
        ? `<div class="vb-tools-box"><strong>${esc(t("stdioOk", { n: testRes.count }))}</strong>${testRes.tools?.length ? `<ul>${testRes.tools.slice(0, 12).map((tl) => `<li><code>${esc(tl.name)}</code>${tl.description ? ` — ${esc(tl.description.slice(0, 80))}` : ""}</li>`).join("")}</ul>` : ""}</div>`
        : `<p class="st-error">${esc(t("stdioFail", { err: testRes.error || t("wrong") }))}</p>`
      : "";
    return `<section class="ap-sec"><div class="ap-stdio-row"><span class="ap-h">${esc(t("stdioTile"))}</span>
      <button type="button" class="mb-btn sm" data-test-stdio="${esc(id)}" ${sheet?.stdioTesting ? "disabled" : ""}>${esc(sheet?.stdioTesting ? t("stdioTesting") : t("stdioTest"))}</button></div>
      <div class="ap-stdio-cmd">${esc(cmdLine)}</div>${envKeys}${toolsHtml}</section>`;
  }

  // Add another app: the address, the name, who may use it. Sign-in is found from the address.
  function address() {
    const bots = MB.bots();
    const sel = `<select name="bot" class="mb-input ap-botsel">${bots.map((b) => `<option value="${esc(b.id)}">${esc(b.name)}</option>`).join("")}</select>`;
    return `<section class="ap-sec"><form class="ap-form ap-addr" data-address>
      <label class="mb-field">${esc(t("addrLabel"))}<input name="url" type="url" inputmode="url" placeholder="${esc(t("addrPh"))}" autocomplete="off" autocapitalize="off" spellcheck="false" data-first /></label>
      <label class="mb-field">${esc(t("nameLabel"))}<input name="name" maxlength="60" placeholder="${esc(t("namePh"))}" autocomplete="off" /></label>
      <label class="mb-field ap-keyrow" hidden>${esc(t("keyH"))}<input name="key" type="password" autocomplete="off" placeholder="${esc(t("keyPlaceholder"))}" /></label>
      ${bots.length ? `<label class="mb-field ap-botline">${esc(t("whoMay"))}${sel}</label><p class="mb-hint ap-botnote">${esc(t("whoNote"))}</p>` : ""}
      <details class="more ap-adv"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>${esc(t("advanced"))}</span></summary><div class="ap-adv-b">
        <label class="mb-field">${esc(t("signHow"))}<select name="auth"><option value="">${esc(t("signAuto"))}</option><option value="oauth">${esc(t("signOauth"))}</option><option value="key">${esc(t("signKey"))}</option><option value="none">${esc(t("signNone"))}</option></select></label>
        <p class="mb-hint">${esc(t("advHelp"))}</p></div></details>
      <div class="ap-acts"><button class="mb-btn primary" data-addbtn>${esc(t("addSign"))}</button><button type="button" class="mb-btn ghost sm" data-open="stdio">${esc(t("stdioModeLocal"))}</button></div>
      <p class="mb-hint ap-fine">${esc(t("fine"))} ${MB.learn("")}</p></form></section>`;
  }

  function foot(x) {
    const oauth = x.auth === "oauth";
    const b = [];
    if (oauth && !(x.paused)) b.push(`<button type="button" class="mb-btn ${x.connected && !x.reconnect ? "" : "primary"} sm" data-signin ${x.setup ? "disabled" : ""}${x.reconnect ? " data-rc" : ""}>${esc(x.reconnect ? t("reconnectChange") : x.some ? t("signAgain") : t("signIn"))}</button>`);
    const confirm = sheet.confirm ? `<div class="st-confirm ap-confirm" role="alertdialog"><div>${t("removeSure", { name: esc(x.name) })}</div>
      <div class="st-confirm-btns"><button type="button" class="mb-btn danger" data-yes>${esc(t("remove"))}</button><button type="button" class="mb-btn ghost" data-no>${esc(t("cancel"))}</button></div></div>` : "";
    // On the "Which Bots may use it?" step the main button is Done: the footer's usual place and size.
    const rm = `<button type="button" class="mb-btn danger sm" data-remove>${esc(t("remove"))}</button>`;
    if (sheet.lead) return `${confirm}<div class="modal-foot ap-foot">${b.join("")}${rm}<span class="spacer"></span><button type="button" class="mb-btn primary" data-chosen>${esc(t("done"))}</button></div>`;
    return `${confirm}<div class="modal-foot ap-foot">${b.join("")}<span class="spacer"></span>${rm}</div>`;
  }

  // What was typed in the sheet's forms, kept in `sheet.vals` so an error or a live update never wipes it.
  const formId = (f) => f.getAttributeNames().find((a) => a.startsWith("data-")) || "form";
  function saveVals(box) {
    sheet.vals ||= {};
    for (const f of box.querySelectorAll("form")) {
      const id = formId(f);
      for (const el of f.elements) {
        if (!el.name) continue;
        sheet.vals[`${id}|${el.name}${el.type === "checkbox" ? `=${el.value}` : ""}`] = el.type === "checkbox" ? el.checked : el.value;
      }
    }
  }
  function restoreVals(box) {
    const v = sheet.vals || {};
    for (const f of box.querySelectorAll("form")) {
      const id = formId(f);
      for (const el of f.elements) {
        if (!el.name) continue;
        const k = `${id}|${el.name}${el.type === "checkbox" ? `=${el.value}` : ""}`;
        if (!(k in v)) continue;
        if (el.type === "checkbox") el.checked = !!v[k]; else el.value = v[k];
      }
    }
  }
  const clearVals = (id) => { if (sheet) sheet.skipSave = true; if (sheet?.vals) for (const k of Object.keys(sheet.vals)) if (k.startsWith(`${id}|`)) delete sheet.vals[k]; };

  function drawSheet() {
    const box = sheet.el.querySelector(".ap-sheet");
    if (sheet.skipSave) sheet.skipSave = false; else saveVals(box);
    const x = find(sheet.key);
    if (!x) { closeSheet(); return; }
    // Keep focus where it was across the redraw (the same control, else the sheet itself).
    const had = document.activeElement && box.contains(document.activeElement) ? document.activeElement : null;
    const fkey = had && [...had.attributes].filter((a) => a.name.startsWith("data-") || a.name === "name").map((a) => `[${a.name}="${CSS.escape(a.value)}"]`).join("");
    const added = !!x.items;
    const isStdio = added && isStdioItem(x.items[0]);
    const sub = x.address ? t("sheetAny") : x.stdioNew ? t("stdioSheetSub") : added ? x.account || (x.custom ? host_of(x) : x.connected ? "" : t("notSignedIn")) : x.google ? t("addGoogle") : "";
    const flag = added && x.custom ? `<div class="ap-quiet"><span class="ap-flag">${esc(t("notReviewed"))}</span></div>` : "";
    const head = `<div class="modal-head ap-head">${(x.address || x.stdioNew) ? `<span class="ap-mark letter add" style="--s:40px" aria-hidden="true">${x.stdioNew ? "&gt;_" : "+"}</span>` : mark(x.mark, x.name)}
      <div class="ap-ht"><h3 id="ap-title" class="st-cut">${esc(x.name)}</h3>${sub ? `<div class="ap-quiet st-cut">${esc(sub).replace(/\./g, ".<wbr>")}</div>` : ""}${flag}</div>
      ${added && (x.connected || x.setup || x.paused) ? state(x) : ""}
      <button type="button" class="modal-close icon-btn" data-close title="${esc(t("close"))}" aria-label="${esc(t("close"))}">${X}</button></div>`;
    let body = "";
    if (x.address) body = locked() ? `<section class="ap-sec"><p class="ap-pro">${esc(t("proLock"))}</p></section>` : address();
    else if (x.stdioNew) body = locked() ? `<section class="ap-sec"><p class="ap-pro">${esc(t("proLock"))}</p></section>` : stdioForm();
    else if (!added && x.google) body = setup("google") + (data.keyReady ? newGoogle() : "");
    else if (!added) body = newLine(x) + setup(x.app) + (x.auth === "key" ? keyField(x, "") : "");
    else {
      // Which Bots may use it leads right after connecting. Then services, sign in again and Remove. The app key, Sign out and Add another account are rare: one closed fold at the foot.
      const needSetup = !!x.app && !ready(x.app), needKey = x.auth === "key" && !x.connected;
      const opts = (needSetup ? "" : setup(x.app)) + (x.auth === "key" && !needKey ? keyField(x, x.items[0].id) : "")
        + `<section class="ap-sec"><div class="ap-row ap-optbtns">${x.some && x.auth !== "none" ? `<button type="button" class="mb-btn sm" data-signout>${esc(t("signOut"))}</button>` : ""}${x.cat || x.google ? `<button type="button" class="mb-btn sm" data-another>${esc(t("anotherAcct"))}</button>` : ""}</div>${sheet.addLabel ? `<form class="ap-form ap-inline" data-anotherform><input class="mb-input" name="label" maxlength="30" placeholder="${esc(t("labelIn"))}" aria-label="${esc(t("labelFor"))}" autocomplete="off" /><button class="mb-btn primary sm">${esc(t("add"))}</button></form>` : ""}</section>`;
      const banner = x.paused ? `<div class="ap-pause" role="status"><span><strong>${esc(t("pausedBanner"))}</strong></span><button type="button" class="mb-btn primary sm" data-approve>${esc(t("reviewAllow"))}</button></div>` : "";
      const stdioBlk = isStdio ? stdioSection(x) : "";
      body = banner + newLine(x) + stdioBlk + (sheet.lead ? whoCan(x, true) : "") + (x.google ? services(x) : "") + (needSetup ? setup(x.app) : "") + (needKey ? keyField(x, x.items[0].id) : "") + (sheet.lead ? "" : whoCan(x))
        + (isStdio ? "" : `<details class="more ap-opts" ${sheet.opts || sheet.change || sheet.addLabel ? "open" : ""}><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>${esc(t("optsShow"))}</span></summary><div class="more-b">${opts}</div></details>`);
    }
    const note = sheet.note ? `<p class="st-error ap-note" role="alert">${esc(sheet.note)}</p>` : "";
    const guided = !x.google && !x.address && !x.stdioNew && !!x.app;
    const ft = added ? foot(x) : !x.google && !x.address && !x.stdioNew && x.auth !== "key" && !(guided && x.setup) ? `<div class="modal-foot ap-foot"><span class="spacer"></span><button type="button" class="mb-btn primary" data-connectnew ${x.setup ? "disabled" : ""}>${esc(guided ? t("connectX", { name: appName(x.app) }) : t("connect"))}</button></div>` : "";
    box.innerHTML = `${head}<div class="modal-body ap-body">${note}${body}</div>${ft}`;
    restoreVals(box);
    MB.hints?.(box);
    box.querySelector("details.ap-opts")?.addEventListener("toggle", (e) => { if (sheet) sheet.opts = e.target.open; });
    box.querySelector("details.ap-hand")?.addEventListener("toggle", (e) => { if (sheet) sheet.hand = e.target.open; });
    if (x.address) { const f = box.querySelector("[data-address]"); if (f) syncAddress(f); }
    if (had) (fkey && box.querySelector(`${had.tagName}${fkey}`) || box).focus();
  }

  // Actions

  // Every new connection starts with the lead Bot at Read and draft and the others off.
  async function startAccess(id, level) {
    const b = lead();
    if (!b || !id) return;
    try { await MB.api("PATCH", `/api/plugins/${enc(id)}`, { access: { [b.id]: level || "draft", "*": "none" } }); } catch { /* the sheet still lets them choose */ }
  }
  // `access` (a copy of a sibling's) is for another service of an account that already exists; without it the new one starts lead Bot only.
  async function addOne(catalog, label, access) {
    const r = await MB.api("POST", "/api/plugins", { catalog, label: label || "" });
    if (access) { try { await MB.api("PATCH", `/api/plugins/${enc(r.id || catalog)}`, { access: { ...access } }); } catch { /* the sheet still lets them choose */ } }
    else await startAccess(r.id || catalog);
    return r;
  }
  async function signIn(id) {
    const r = await MB.api("POST", `/api/plugins/${enc(id)}/connect`, { origin: location.origin });
    location.href = r.url; // The sign-in page comes back to #accounts when done.
  }
  // Adds a catalogue app and goes straight to its sign-in (or its sheet, when it needs a key or setup).
  async function connectNew(x, ret) {
    if (x.google || x.setup || x.auth === "key") return openSheet(x.key, ret);
    await act(async () => { const r = await addOne(x.cat.id); if (x.auth !== "none") await signIn(r.id || x.cat.id); });
  }
  // Hands the setup to the lead Bot: closes the windows and puts the request in its chat box for the owner to send.
  function askBot(app) {
    const b = lead();
    if (!b) return;
    closeSheet(false);
    MB.closeApps?.();
    MB.draftTo(b.id, app ? t("askMsgApp", { app: appName(app) }) : t("askMsgAll"));
  }

  // Add another app: the choice of sign-in follows what the address says, unless Advanced overrides it.
  const addrAuth = (f) => f.elements.auth.value || sheet?.probe?.auth || "oauth";
  function syncAddress(f) {
    const a = addrAuth(f);
    const keyRow = f.querySelector(".ap-keyrow");
    if (keyRow) keyRow.hidden = a !== "key";
    const btn = f.querySelector("[data-addbtn]");
    if (btn) btn.textContent = a === "key" ? t("saveKey") : a === "none" ? t("add") : t("addSign");
  }
  // Looks the address up once per address. The promise stays on the sheet so a submit can wait for the same lookup.
  function probeAddress(f) {
    const url = (f.elements.url.value || "").trim();
    if (!sheet || !/^https:\/\//i.test(url)) return Promise.resolve();
    if (sheet.probed === url && sheet.probeP) return sheet.probeP;
    const s = sheet;
    s.probed = url;
    s.probeErr = "";
    s.probeP = (async () => {
      let r = null, err = "";
      try { r = await MB.api("GET", `/api/plugins/probe?url=${enc(url)}`); } catch (e) { err = fail(e); }
      const cur = s.el.querySelector("[data-address]");
      if (sheet !== s || !cur || (cur.elements.url.value || "").trim() !== url) return;
      s.probe = r || null;
      s.probeErr = err;
      if (r && r.name && !cur.elements.name.value.trim() && !s.nameTouched) cur.elements.name.value = r.name;
      syncAddress(cur);
    })();
    return s.probeP;
  }

  function wireSheet(el) {
    el.addEventListener("focusout", (e) => { if (e.target.name === "url" && e.target.form?.matches("[data-address]")) probeAddress(e.target.form); });
    el.addEventListener("input", (e) => {
      if (e.target.name === "name") sheet.nameTouched = true;
      if (e.target.name === "url") { sheet.probed = ""; sheet.probeP = null; sheet.probe = null; sheet.probeErr = ""; }
    });
    el.addEventListener("change", (e) => { if (e.target.name === "auth" && e.target.form) syncAddress(e.target.form); });
    el.addEventListener("click", (e) => {
      const tg = e.target.closest("button, [data-go]");
      if (!tg || !sheet) return;
      const x = find(sheet.key);
      if (tg.matches("[data-close]")) return closeSheet();
      if (tg.matches('[data-open="stdio"]')) { sheet.key = "stdio"; return drawSheet(); }
      if (tg.dataset.stdioPreset) {
        const pr = (stdioData?.presets || []).find((p) => p.id === tg.dataset.stdioPreset);
        if (!pr) return;
        sheet.stdioPreset = pr.id;
        sheet.vals ||= {};
        sheet.vals["data-stdioform|name"] = pr.name;
        sheet.vals["data-stdioform|command"] = pr.command;
        sheet.vals["data-stdioform|args"] = (pr.args || []).join(" ");
        sheet.envRows = (pr.env || []).length ? pr.env.map((k) => ({ k, v: "" })) : [{ k: "", v: "" }];
        sheet.skipSave = true;
        return drawSheet();
      }
      if (tg.matches("[data-stdio-addenv]")) {
        const box = el.querySelector(".ap-sheet");
        if (box) saveVals(box);
        const f = el.querySelector("[data-stdioform]");
        const rows = [];
        for (let i = 0; i < 32; i++) {
          const ke = f?.elements?.[`env_k_${i}`], ve = f?.elements?.[`env_v_${i}`];
          if (!ke && !ve) break;
          rows.push({ k: ke.value, v: ve.value });
        }
        rows.push({ k: "", v: "" });
        sheet.envRows = rows;
        sheet.skipSave = true;
        return drawSheet();
      }
      if (tg.dataset.testStdio) {
        const sid = tg.dataset.testStdio;
        sheet.stdioTesting = true;
        drawSheet();
        (async () => {
          try {
            const res = await MB.api("POST", `/api/mcp-stdio/${enc(sid)}/test`, {});
            if (sheet) {
              sheet.stdioTesting = false;
              sheet.stdioTest = { id: sid, ...res };
              if (res?.plugins?.catalog) data = res.plugins;
              drawSheet();
            }
          } catch (err) {
            if (sheet) {
              sheet.stdioTesting = false;
              sheet.stdioTest = { id: sid, ok: false, error: fail(err) };
              drawSheet();
            }
          }
        })();
        return;
      }
      if (tg.dataset.level !== undefined) return setLevel(x, tg.dataset.who, tg.dataset.level);
      if (tg.matches("[data-chosen]")) { markChosen(x.items.map((i) => i.id)); sheet.lead = false; return drawSheet(); }
      if (tg.dataset.guide) return askBot(tg.dataset.guide);
      if (tg.matches("[data-approve]")) return act(() => Promise.all(x.items.filter((i) => i.paused).map((i) => MB.api("POST", `/api/plugins/${enc(i.id)}/approve-tools`))), t("toast_allowed"));
      if (tg.dataset.change) { sheet.change = tg.dataset.change; drawSheet(); return sheet.el.querySelector("form input")?.focus(); }
      if (tg.matches("[data-signin]")) return act(() => signIn(x.items.find((i) => !i.connected)?.id || x.items.find((i) => i.needsReconnect)?.id || x.items[0].id));
      if (tg.matches("[data-signout]")) return act(() => Promise.all(x.items.map((i) => MB.api("POST", `/api/plugins/${enc(i.id)}/disconnect`))), t("toast_signedOut"));
      if (tg.matches("[data-another]")) { sheet.addLabel = true; drawSheet(); return sheet.el.querySelector("[data-anotherform] input")?.focus(); }
      if (tg.matches("[data-remove]")) { sheet.confirm = true; drawSheet(); return sheet.el.querySelector("[data-no]")?.focus(); }
      if (tg.matches("[data-no]")) { sheet.confirm = false; return drawSheet(); }
      if (tg.matches("[data-yes]")) {
        const ids = x.items.map((i) => i.id);
        const del = (p) => isStdioItem(p) ? MB.api("DELETE", `/api/mcp-stdio/${enc(p.id)}`) : MB.api("DELETE", `/api/plugins/${enc(p.id)}`);
        closeSheet();
        return act(async () => { const r = await Promise.all(x.items.map(del)); await loadStdio(); return r[0]; }, t("toast_removed"));
      }
      if (tg.dataset.addsvc) return act(() => addOne(tg.dataset.addsvc, x.label, x.items[0].access), t("toast_addedSvc"));
      if (tg.dataset.rmsvc) return act(() => MB.api("DELETE", `/api/plugins/${enc(tg.dataset.rmsvc)}`), t("toast_removed"));
      if (tg.matches("[data-connectnew]")) return act(async () => { const r = await addOne(x.cat.id); if (x.auth !== "none") await signIn(r.id || x.cat.id); });
    });
    el.addEventListener("submit", async (e) => {
      e.preventDefault();
      const f = e.target;
      const v = (n) => (f.elements[n]?.value || "").trim();
      const x = find(sheet.key);
      if (f.dataset.app) {
        const app = f.dataset.app;
        return act(async () => { const r = await MB.api("POST", `/api/plugin-apps/${app}`, { clientId: v("id"), clientSecret: v("secret") }); sheet && (sheet.change = false); return r; }, t("toast_appKeySaved", { app: appName(app) }));
      }
      if (f.dataset.key !== undefined) {
        const key = f.elements.key.value;
        return act(async () => {
          let id = f.dataset.key;
          if (!id) { const r = await addOne(x.cat.id); id = r.id || x.cat.id; sheet.key = id; }
          const r = await MB.api("POST", `/api/plugins/${enc(id)}/key`, { key, ...(f.elements.project_id ? { project_id: (f.elements.project_id.value || "").trim(), host: f.elements.host.value } : {}) });
          if (sheet) { sheet.change = false; clearVals("data-key"); }
          return r;
        }, t("toast_keySaved"));
      }
      if (f.matches("[data-newgoogle]")) {
        const label = v("label");
        const ids = [...f.querySelectorAll("input[name=svc]:checked")].map((i) => i.value);
        if (!ids.length) { sheet.note = t("pickOne"); return drawSheet(); }
        return act(async () => {
          let first = null;
          for (const id of ids) { const r = await addOne(id, label); first ||= r.id; }
          clearVals("data-newgoogle");
          await signIn(first);
        });
      }
      if (f.matches("[data-anotherform]")) {
        const label = v("label");
        if (!label) return;
        const cats = x.google ? x.items.map((i) => base(i)?.id).filter(Boolean) : [x.cat.id];
        return act(async () => {
          let first = null;
          for (const c of cats) { const r = await addOne(c, label); first ||= r.id; }
          sheet.addLabel = false;
          clearVals("data-anotherform");
          sheet.key = x.google ? `google:${label}` : first;
        }, t("toast_addedSign"));
      }
      if (f.matches("[data-stdioform]")) {
        const name = v("name"), command = v("command"), args = splitArgs(v("args")), bot = v("bot") || lead()?.id || "";
        if (!name || !command) { sheet.note = t("stdioNeedCmd"); return drawSheet(); }
        const env = {};
        for (let i = 0; i < 32; i++) {
          const ke = f.elements[`env_k_${i}`], ve = f.elements[`env_v_${i}`];
          if (!ke && !ve) break;
          const k = (ke.value || "").trim(), val = ve.value || "";
          if (k && val) env[k] = val;
        }
        return act(async () => {
          const r = await MB.api("POST", "/api/mcp-stdio", { name, command, args, env, bot, preset: sheet.stdioPreset || null });
          if (r?.plugins?.catalog) data = r.plugins;
          await loadStdio();
          clearVals("data-stdioform");
          if (sheet) { sheet.envRows = null; sheet.stdioPreset = null; sheet.key = r.id; }
          return r;
        }, t("toast_added"));
      }
      if (f.matches("[data-address]")) {
        const url = v("url");
        if (!/^https:\/\//i.test(url)) { sheet.note = t("httpsOnly"); return drawSheet(); }
        // Wait for the lookup that is already running for this address (or start it); when it failed, say so and add nothing
        // (unless sign-in was picked by hand under Advanced).
        const s0 = sheet;
        await probeAddress(f);
        if (sheet !== s0) return;
        if (sheet.probeErr && !f.elements.auth.value) { sheet.note = sheet.probeErr; return drawSheet(); }
        const auth = addrAuth(f);
        let name = v("name");
        if (!name) name = sheet.probe?.name || (() => { try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return url; } })();
        const bot = v("bot") || lead()?.id || "";
        const key = f.elements.key ? f.elements.key.value : "";
        return act(async () => {
          const r = await MB.api("POST", "/api/plugins", { name, url, auth, bot });
          if (bot) { try { await MB.api("PATCH", `/api/plugins/${enc(r.id)}`, { access: { [bot]: "read", "*": "none" } }); } catch { /* the server may have set it already */ } }
          clearVals("data-address");
          sheet.key = r.id;
          if (auth === "key" && key) await MB.api("POST", `/api/plugins/${enc(r.id)}/key`, { key });
          else if (auth === "oauth") await signIn(r.id);
        }, t("toast_added"));
      }
    });
  }

  function setLevel(x, who, level) {
    markChosen(x.items.map((p) => p.id));
    if (sheet) sheet.lead = false;
    act(() => Promise.all(x.items.map((p) => {
      const access = { ...(p.access || {}) };
      if (who === "*") { if (level) access["*"] = level; else delete access["*"]; }
      else {
        // Off under a level for every Bot is saved as "none" for this Bot only.
        const l = level || (access["*"] && access["*"] !== "none" ? "none" : "");
        if (l) access[who] = l; else delete access[who];
      }
      return MB.api("PATCH", `/api/plugins/${enc(p.id)}`, { access });
    })), t("toast_saved"));
  }

  function wire(el) {
    if (el._apWired) return;
    el._apWired = true;
    el.addEventListener("input", (e) => {
      if (e.target.classList.contains("ap-search")) { query = e.target.value; applyFilter(); return; }
      const bf = e.target.dataset.bf;
      if (bf && e.target.type !== "checkbox") { bridgeForm[bf] = e.target.value; return; }
      if (e.target.matches("[data-bp-import-text]")) bpImportText = e.target.value;
    });
    el.addEventListener("focusout", () => {
      if (!bridgesDirty || door !== "door3") return;
      setTimeout(() => { if (bridgesDirty && door === "door3" && !door3Focused()) { bridgesDirty = false; draw(); } }, 120);
    });
    el.addEventListener("change", (e) => {
      const bf = e.target.dataset.bf;
      if (bf) bridgeForm[bf] = e.target.type === "checkbox" ? e.target.checked : e.target.value;
      if (e.target.matches("[data-bp-bot]")) bpBotId = e.target.value;
    });
    el.addEventListener("submit", async (e) => {
      if (!e.target.matches("[data-bridge-form]")) return;
      e.preventDefault();
      if (!bridgeForm.name.trim()) { bridgeErr = t("bridgeNeedName"); return draw(); }
      if (!bridgeForm.botId) { bridgeErr = t("bridgeNeedBot"); return draw(); }
      const btn = e.target.querySelector("[data-bridge-submit]");
      if (btn) { btn.disabled = true; btn.textContent = t("bridgeSaving"); }
      try {
        const res = await MB.api("POST", "/api/bridges", {
          name: bridgeForm.name.trim(), platform: bridgeForm.platform, bot_id: bridgeForm.botId,
          callback_allowlist: bridgeForm.allowlist.trim(), require_approval: !!bridgeForm.requireApproval,
        });
        newBridgeSecret = { path: res.path, secret: res.secret };
        bridgeForm.name = ""; bridgeForm.allowlist = ""; bridgeErr = "";
        await loadBridges(true);
      } catch (err) {
        bridgeErr = fail(err);
        draw();
      }
    });
    el.addEventListener("click", async (e) => {
      const doorBtn = e.target.closest("[data-door]");
      if (doorBtn) {
        e.preventDefault();
        door = doorBtn.dataset.door;
        draw();
        if (door === "door3") loadBridges();
        return;
      }
      const copyBtn = e.target.closest("[data-copy-val]");
      if (copyBtn) { e.preventDefault(); return copyVal(copyBtn.dataset.copyVal); }
      const togBtn = e.target.closest("[data-bridge-toggle]");
      if (togBtn) {
        e.preventDefault();
        try {
          await MB.api("PATCH", `/api/bridges/${enc(togBtn.dataset.bridgeToggle)}`, { enabled: togBtn.dataset.enabled !== "1" });
          await loadBridges(true);
        } catch (err) { bridgeErr = fail(err); draw(); }
        return;
      }
      const delBtn = e.target.closest("[data-bridge-del]");
      if (delBtn) {
        e.preventDefault();
        try {
          await MB.api("DELETE", `/api/bridges/${enc(delBtn.dataset.bridgeDel)}`);
          if (newBridgeSecret) newBridgeSecret = null;
          await loadBridges(true);
        } catch (err) { bridgeErr = fail(err); draw(); }
        return;
      }
      if (e.target.closest("[data-open-today]")) { e.preventDefault(); MB.closeApps?.(); MB.openView?.("waiting"); return; }
      const stCopy = e.target.closest("[data-starter-copy]");
      if (stCopy) {
        e.preventDefault();
        const st = (startersData?.starters || []).find((x) => x.id === stCopy.dataset.starterCopy);
        if (st) copyVal(JSON.stringify(st.blueprint, null, 2));
        return;
      }
      const stDl = e.target.closest("[data-starter-dl]");
      if (stDl) {
        e.preventDefault();
        const st = (startersData?.starters || []).find((x) => x.id === stDl.dataset.starterDl);
        if (st) dlBlob(`${st.id}.json`, "application/json", JSON.stringify(st.blueprint, null, 2));
        return;
      }
      const bpExp = e.target.closest("[data-bp-export]");
      if (bpExp) {
        e.preventDefault();
        const fmt = bpExp.dataset.bpExport;
        const bid = bpBotId || MB.bots?.()?.[0]?.id;
        if (!bid) return MB.toast?.(t("bridgeNeedBot"), { kind: "error" });
        try {
          const r = await fetch(`/api/bots/${enc(bid)}/blueprint${fmt === "md" ? "?format=md" : ""}`);
          if (!r.ok) throw new Error(t("wrong"));
          dlBlob(`bot-blueprint.${fmt}`, fmt === "md" ? "text/markdown" : "application/json", await r.text());
        } catch (err) { MB.toast?.(fail(err), { kind: "error" }); }
        return;
      }
      const bpImp = e.target.closest("[data-bp-import-go]");
      if (bpImp) {
        e.preventDefault();
        const rawText = (el.querySelector("[data-bp-import-text]")?.value ?? bpImportText).trim();
        if (!rawText) { bridgeErr = t("bpImportEmpty"); return draw(); }
        bpImportText = rawText;
        bpImp.disabled = true; bpImp.textContent = t("bpImporting");
        try {
          const parsed = JSON.parse(rawText);
          const res = await MB.api("POST", "/api/bots/blueprint/import", parsed);
          bpStatus = t("bpImported", { name: res.bot?.name || "", n: res.imported?.routines || 0 });
          bpImportText = ""; bridgeErr = "";
          MB.toast?.(bpStatus);
          draw();
        } catch (err) {
          bpStatus = "";
          bridgeErr = fail(err);
          draw();
        }
        return;
      }
      const ask = e.target.closest("[data-askbot]");
      if (ask) { e.preventDefault(); MB.closeApps?.(); MB.draftTo(ask.dataset.askbot, t("askMsgAll")); return; }
      const soon = e.target.closest("[data-soon]");
      if (soon) {
        e.preventDefault();
        const m = interest();
        m[soon.dataset.soon] = Date.now();
        store.set("mb-apps-interest", m);
        if (data) { data.interest = [...new Set([...(Array.isArray(data.interest) ? data.interest : []), soon.dataset.soon])]; }
        // Tell the server too; the tap still counts here when it is offline or the server is older.
        MB.api("POST", "/api/plugins/interest", { id: soon.dataset.soon }).catch(() => {});
        soon.classList.add("noted");
        soon.setAttribute("aria-pressed", "true");
        soon.textContent = `${soon.dataset.name || soon.textContent} · ${t("noted")}`;
        return;
      }
      if (e.target.closest("[data-addr]")) { e.preventDefault(); return openSheet("address", e.target); }
      const go = e.target.closest("[data-go]");
      const tg = e.target.closest("[data-open]");
      if (!tg) return;
      e.preventDefault();
      const key = tg.dataset.open;
      // GitHub has one home: its sign-in block lower on this page. The tile takes you there.
      if (key === "new:github" && document.getElementById("atab-github")) return gotoGithub();
      // Web search has its own sheet (keys for four search companies): features/search.js.
      if ((key === "new:websearch" || key === "websearch") && MB.openWebSearch) return MB.openWebSearch(tg);
      if (go && key.startsWith("new:")) return connectNew(find(key), tg);
      if (go) { const x = find(key); return act(() => signIn(x.items.find((i) => !i.connected)?.id || x.items[0].id)); }
      openSheet(key, tg);
    });
  }

  MB.settingsTab({
    id: "accounts", title: "Apps", order: 45, page: "accounts",
    get words() { return T.en.words + " " + T.es.words + " posthog analytics"; },
    summary() {
      if (!data) { load(); return t("sumStart"); }
      const g = groups();
      const on = g.filter((x) => x.connected).length;
      const off = g.length - on;
      if (!g.length) return t("sumNone");
      return { text: `${t("sumOn", { on })}${off ? t("sumWait", { off }) : ""}`, needs: off > 0 };
    },
    render(el) {
      host = el;
      query = "";
      wire(el);
      draw();
      load();
      if (door === "door3") loadBridges();
    },
  });

  // Live updates when an account connects. (The app opens Apps on a return to #accounts.)
  MB.on("plugins", () => { if (host && host.isConnected) load(); });
  MB.on("workflowBridge", () => { if (host && host.isConnected && door === "door3" && !bridgesLoading) loadBridges(false); });

  // Settings has a Vault page too, so the Vault is found there by name. It opens the Vault window.
  MB.settingsTab({
    id: "vault", title: t("vaultTitle"), order: 46, page: "vault", lead: t("vaultLead"),
    words: "vault saved logins passwords sign in sites keys 1password bóveda contraseñas",
    summary: () => t("vaultSummary"),
    render(el) {
      el.innerHTML = `<div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("vaultPasswords"))}</div><div class="mb-sub">${esc(t("vaultSub"))}</div></div>
        <div class="s-acts"><button type="button" class="mb-btn primary sm" data-open-vault>${esc(t("openVault"))}</button></div></div></div>`;
      el.onclick = (e) => { if (e.target.closest("[data-open-vault]")) MB.openVault(); };
    },
  });
})();
