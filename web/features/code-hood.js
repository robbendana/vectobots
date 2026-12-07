// VectoCode, "Under the hood": the extra tabs a tinkerer or an experienced developer wants, in four sections: Files, Terminal, History (Proposals, Changes,
// Versions, Checks) and Activity (Log, Cost). Behind them: pull requests, branches, commits, checks, logs, rollback and previews, and runs and cost. Everything is behind one switch,
// "Show details", kept per project on this device. Nothing here is used by Bots: every merge, revert, rollback and file save needs a tap on
// a confirm step that names exactly what it does. The server routes are /api/vc/projects/{id}/... (docs/vectocode-build-contract.md, code_hood.rs).
// Secrets are never shown: the server hides them in logs, and this file masks the usual token shapes again before drawing a line.
(() => {
  "use strict";
  const esc = (x) => MB.esc(x);

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es", else English. Callers escape any vars they pass in. ----
  const T = {
    en: {
      fail: "That did not work. Try again.", aBot: "A Bot", loading: "Loading…", couldNot: "Could not load this", tryAgain: "Try again", cancel: "Cancel", copied: "Copied", cantCopy: "Could not copy. Select the text and copy it.",
      s_prs: "Proposals", st_prs: "Proposed changes", te_prs: "Pull requests", s_branches: "Versions", st_branches: "Versions", te_branches: "Branches",
      s_history: "History", st_history: "History", te_history: "Commits. Undo this is a revert.", s_checks: "Checks", st_checks: "Checks", te_checks: "Automated tests (CI)",
      s_logs: "Logs", st_logs: "What happened", te_logs: "Build and run logs", s_files: "Files", st_files: "Files", te_files: "Edit the files in the repo copy",
      s_terminal: "Terminal", st_terminal: "Terminal", te_terminal: "Command line", s_goback: "Go back", st_goback: "Go back to an earlier version", te_goback: "Rollback, and preview links",
      s_runs: "Runs and cost", st_runs: "Runs and cost", te_runs: "Usage for each run",
      ck_passed: "Passed", ck_failed: "Failed", ck_running: "Running", ck_waiting: "Waiting", ck_none: "No checks", ck_skipped: "Skipped",
      noReadable: "No readable changes to show for this file.", chFile: "Changes in this file", addedC: "Added: ", removedC: "Removed: ",
      openPvOf: "Open the preview of {label} in a new tab", preview: "Preview", noPreview: "No preview yet", proposalN: "proposal #{n}",
      edNeeds: "Open in my editor needs this project to be on GitHub.", edOpen: "Open in my editor", edVs: "Open in VS Code", edVsSub: "Needs VS Code on this computer", edCu: "Open in Cursor", edCuSub: "Needs Cursor on this computer",
      edCopy: "Copy clone command", edCopySub: "Paste it in a terminal on your computer",
      mth_squash: "Squash", mtd_squash: "all the changes become one step", mth_merge: "Merge", mtd_merge: "every step is kept, plus one joining step", mth_rebase: "Rebase", mtd_rebase: "the steps are replayed one by one on top of the main line",
      show: "Show", f_open: "Open", f_closed: "Closed", f_all: "All", merged: "Merged", closed: "Closed", prRow: "#{n} · {head} into {base}",
      noOpenPr: "No open proposals", nothingYet: "Nothing here yet", prEmptySub: "When you or a Bot offers a change for review, it shows here.", propose: "Propose a change", allProps: "All proposals",
      title: "Title", whatChanges: "What changes, in a sentence or two", takeFrom: "Take the changes from ", headBr: "(the head branch)", putInto: "Put them into ", baseBr: "(the base branch)", openProposal: "Open proposal", putLive: "Put {b} live",
      cantMerge: "This cannot be merged right now.", clash: "This has a clash with the main line. Fix it on GitHub first.", mergeT: "Merge #{n}, \"{title}\"?", skipSafe: "This skips the safety check the server asked for. ",
      mergeBody: "This puts the changes from {head} into {base}. Method: {m} ({d}). You can undo it later from History.", yesMergeAny: "Yes, merge #{n} anyway", yesMerge: "Yes, merge #{n}", howMerge: "How to merge",
      mergeAny: "Merge anyway…", mergeThis: "Merge this change", prLine: "Pull request #{n} · {head} into {base}", checks: "Checks", autoTests: "Automated tests on this change", lookBefore: "Look at this change before it goes out",
      filesChanged: "Files changed ({n})", noFiles: "No files", noFilesSub: "This proposal does not change any file.", comments: "Comments ({n})", noComments: "No comments yet.", addComment: "Add a comment", sendComment: "Send comment",
      mergeW: "Merge", statusW: "Status", mergedN: "Merged #{n}.", commentSent: "Comment sent.", needTitle: "Give the proposal a title.", twoDiff: "Pick two different versions.", propOpened: "Proposal opened.",
      brAB: "{a} ahead · {b} behind", inUse: "In use", noCopies: "No versions yet", noCopiesSub: "Connect a repo to this project to see its versions.", startCopy: "Start a new version", name: "Name", brPh: "try-new-header",
      startFrom: "Start from", sideCopy: "A new branch is a safe side copy. Your main line does not change.", createCopy: "Create version", errBranch: "Use letters, numbers, dots, dashes and slashes, and start with a letter or number.", createdN: "Created {nm}.",
      getLatest: "Get the latest", upToDate: "Already up to date.", change1: "1 new change arrived.", changeN: "{n} new changes arrived.", latestCame: "The latest from GitHub came in.",
      latestKept: "Files that were already here and differ from GitHub's were kept as they were.", latestApart: "The working copy you are on was not changed.",
      workCopy: "Working copy", theWorkCopy: "the working copy", undoQ: "Undo \"{s}\"?", undoBody: "This adds a new step that reverses {sha} on {branch}. Nothing is erased: the old step stays in the history.", yesUndo: "Yes, undo {sha}",
      hideCh: "Hide changes", seeCh: "See changes", undoThis: "Undo this", noHistory: "No history yet", noHistorySub: "Each saved change shows up here, newest first.", undidN: "Undid {sha} with a new step.",
      forRef: "For {ref}", openIn: "Open {name} in a new tab", noChecks: "No checks yet", noChecksSub: "When GitHub runs tests on your change, the results show here.", checkAgain: "Check again",
      k_build: "Build", k_run: "Run", whichLog: "Which log", keepRef: "Keep refreshing", newLines: "New lines every few seconds", buildLog: "Build log", runLog: "Run log", nothingLogged: "Nothing logged yet",
      buildOut: "Build and deploy output shows here.", botsDid: "What your Bots did in this project shows here.", copyLog: "Copy log", refresh: "Refresh", secretsHidden: "Secrets are hidden in every line.",
      whereYou: "Where you are", top: "Top", searchCode: "Search the code", searchPh: "A word or a few words", search: "Search", searchFail: "The search did not work", match1: "{c} match", matchN: "{c} matches", file1: "1 file", fileN: "{n} files",
      matchesIn: "{m} in {f}", noMatches: "No matches", forQ: "For \"{q}\"", clearSearch: "Clear search", nothingFound: "Nothing found", tryShort: "Try a shorter word. The search ignores capital letters and skips secret files.",
      lineN: "Line {n}", showingFirst: "Showing the first {n}. Search for something more exact to see the rest.", backResults: "Back to results", backFiles: "Back to files", notText: "This is not a text file", onlyText: "Only text files can be opened here.",
      matchLine: "The match is on line {n}, marked in the box.", reloadFile: "Reload this file", contents: "Contents", saveQ: "Save {path}?",
      saveBody: "This replaces the file in the repo copy with what is in the box. Bots will see the new version straight away. You can undo it from History once it is saved.", yesSave: "Yes, save {name}", saveFile: "Save file", discard: "Discard edits",
      shortcut: "A shortcut. Not opened here.", emptyFolder: "This folder is empty", nothingHere: "Nothing to show here.", noSecretFiles: "Secret files such as .env are never shown or saved here.", savedPath: "Saved {path}.",
      end_exit: "The shell ended.", end_idle: "It closed by itself after 15 minutes with no typing.", end_stop: "You stopped it.", end_gone: "The session is gone.", sessEnded: "The session ended.",
      alreadyOpen: "A terminal is already open for this project. Stop it first.", noLive: "A live terminal could not be opened here.", noAnswer: "The live terminal did not answer. You can run one command at a time below.",
      noLiveOne: "A live terminal could not be opened here. You can run one command at a time below.", dropped: "The connection dropped.", p_live: "Live", p_connecting: "Connecting", p_ended: "Ended", p_blocked: "Not available", p_idle: "Not started",
      oneCmdNote: "Runs one command at a time, starting in the repo copy. No programs that wait for you to type.", command: "Command", running: "Running…", run: "Run", notRun: "Not run", done: "Done", exitN: "Exit {n}",
      outputOf: "Output of {cmd}", noOutput: "(no output)", earlierCmds: "Earlier commands", doneL: "done", exitL: "exit {n}", useAgain: "Use again", noCmds: "No commands yet", noCmdsSub: "Type one above. The ones you run are listed here.",
      reconnect: "Reconnect", startTerm: "Start terminal", oneInstead: "Run one command instead", m_files: "Files", m_terminal: "Terminal", m_history: "History", m_activity: "Activity", g_prs: "Proposals", g_changes: "Changes", g_versions: "Versions", g_checks: "Checks", g_log: "Log", g_cost: "Cost", termNote: "This terminal can reach everything the app can on this server. Keys are hidden when they print. It closes after 15 minutes without typing.",
      liveTerm: "Live terminal", typeBelow: "Type below and press Enter", openingShell: "Opening the shell…", termOut: "Terminal output", typeCmd: "Type a command", send: "Send", interrupt: "Interrupt",
      stopQ: "Stop this terminal?", stopBody: "This ends the shell and everything it started, such as a server you left running. Files you saved stay as they are.", yesStop: "Yes, stop the terminal", stop: "Stop", connectingDots: "Connecting…",
      pickEarlier: "Pick an earlier version. Nothing is deleted: going back adds a new version.", vNamed: "{target} version from {when}", vPlain: "Version version from {when}", anEarlier: "an earlier time", noGoBack: "Going back is not possible for this version.",
      newest: " · newest", goGhMain: "This puts that version's files on GitHub's main line, on top of everything there now. Nothing is erased. If your site is linked to GitHub, it goes live.", goQ: "Go back to the {nm}?", goGh: "This pushes a new branch on GitHub that undoes everything after that version. Your history is kept and nothing is overwritten.",
      goOther: "This asks {to} to make that version the live one again. The newer versions are kept.", yesGo: "Yes, go back to this version", goThis: "Go back to this version", nothingSent: "Nothing sent out yet",
      nothingSentSub: "After you deploy, every version is listed here so you can go back to it.", pvLinks: "Preview links", noPvLinks: "No preview links yet", noPvLinksSub: "A link to look at a change before it goes out shows here.", goneDone: "Done. A new version was recorded.", goneMain: "Done. The earlier version is now on GitHub's main line.",
      botChanges: "Changes Bots made", changedFile: "changed a file", workCopyB: " · working copy {b}", stillRunning: "Still running", underMin: "Under a minute", minN: "{m} min", run1: "Across these 1 run", runN: "Across these {n} runs",
      tokens: "{n} tokens", eachRun: "Each run", noRuns: "No runs yet", noRunsSub: "When your Bots work on this project, each run and its cost shows here.", underHood: "Under the hood", showDetails: "Show details",
    },
    es: {
      fail: "No funcionó. Inténtalo de nuevo.", aBot: "Un Bot", loading: "Cargando…", couldNot: "No se pudo cargar esto", tryAgain: "Intentar de nuevo", cancel: "Cancelar", copied: "Copiado", cantCopy: "No se pudo copiar. Selecciona el texto y cópialo.",
      s_prs: "Propuestas", st_prs: "Cambios propuestos", te_prs: "Pull requests", s_branches: "Versiones", st_branches: "Versiones", te_branches: "Ramas (branches)",
      s_history: "Historial", st_history: "Historial", te_history: "Commits. Deshacer esto es un revert.", s_checks: "Revisiones", st_checks: "Revisiones", te_checks: "Pruebas automáticas (CI)",
      s_logs: "Registros", st_logs: "Qué pasó", te_logs: "Registros de compilación y ejecución", s_files: "Archivos", st_files: "Archivos", te_files: "Edita los archivos de la copia del repositorio",
      s_terminal: "Terminal", st_terminal: "Terminal", te_terminal: "Línea de comandos", s_goback: "Volver atrás", st_goback: "Volver a una versión anterior", te_goback: "Rollback y enlaces de vista previa",
      s_runs: "Ejecuciones y costo", st_runs: "Ejecuciones y costo", te_runs: "Uso de cada ejecución",
      ck_passed: "Pasó", ck_failed: "Falló", ck_running: "En curso", ck_waiting: "En espera", ck_none: "Sin revisiones", ck_skipped: "Omitida",
      noReadable: "No hay cambios legibles para mostrar en este archivo.", chFile: "Cambios en este archivo", addedC: "Agregado: ", removedC: "Quitado: ",
      openPvOf: "Abrir la vista previa de {label} en una pestaña nueva", preview: "Vista previa", noPreview: "Aún no hay vista previa", proposalN: "propuesta #{n}",
      edNeeds: "Abrir en mi editor requiere que este proyecto esté en GitHub.", edOpen: "Abrir en mi editor", edVs: "Abrir en VS Code", edVsSub: "Requiere VS Code en esta computadora", edCu: "Abrir en Cursor", edCuSub: "Requiere Cursor en esta computadora",
      edCopy: "Copiar el comando de clonación", edCopySub: "Pégalo en una terminal de tu computadora",
      mth_squash: "Un solo paso", mtd_squash: "todos los cambios se vuelven un solo paso", mth_merge: "Fusionar", mtd_merge: "se conserva cada paso, más un paso que los une", mth_rebase: "Reordenar", mtd_rebase: "los pasos se repiten uno por uno encima de la línea principal",
      show: "Mostrar", f_open: "Abiertas", f_closed: "Cerradas", f_all: "Todas", merged: "Fusionada", closed: "Cerrada", prRow: "#{n} · {head} hacia {base}",
      noOpenPr: "No hay propuestas abiertas", nothingYet: "Aún no hay nada aquí", prEmptySub: "Cuando tú o un Bot propongan un cambio para revisar, aparecerá aquí.", propose: "Proponer un cambio", allProps: "Todas las propuestas",
      title: "Título", whatChanges: "Qué cambia, en una o dos frases", takeFrom: "Tomar los cambios de ", headBr: "(la rama de origen)", putInto: "Ponerlos en ", baseBr: "(la rama de destino)", openProposal: "Abrir propuesta", putLive: "Poner {b} en vivo",
      cantMerge: "No se puede fusionar ahora.", clash: "Choca con la línea principal. Arréglalo primero en GitHub.", mergeT: "¿Fusionar #{n}, \"{title}\"?", skipSafe: "Esto se salta la revisión de seguridad que pidió el servidor. ",
      mergeBody: "Esto pasa los cambios de {head} a {base}. Método: {m} ({d}). Después puedes deshacerlo desde Historial.", yesMergeAny: "Sí, fusionar #{n} de todos modos", yesMerge: "Sí, fusionar #{n}", howMerge: "Cómo fusionar",
      mergeAny: "Fusionar de todos modos…", mergeThis: "Fusionar este cambio", prLine: "Pull request #{n} · {head} hacia {base}", checks: "Revisiones", autoTests: "Pruebas automáticas de este cambio", lookBefore: "Mira este cambio antes de que salga",
      filesChanged: "Archivos cambiados ({n})", noFiles: "Sin archivos", noFilesSub: "Esta propuesta no cambia ningún archivo.", comments: "Comentarios ({n})", noComments: "Aún no hay comentarios.", addComment: "Agregar un comentario", sendComment: "Enviar comentario",
      mergeW: "Fusionar", statusW: "Estado", mergedN: "Fusionada #{n}.", commentSent: "Comentario enviado.", needTitle: "Ponle un título a la propuesta.", twoDiff: "Elige dos versiones distintas.", propOpened: "Propuesta abierta.",
      brAB: "{a} adelante · {b} atrás", inUse: "En uso", noCopies: "Aún no hay versiones", noCopiesSub: "Conecta un repositorio a este proyecto para ver sus versiones.", startCopy: "Empezar una versión nueva", name: "Nombre", brPh: "probar-encabezado",
      startFrom: "Empezar desde", sideCopy: "Una rama nueva es una copia aparte y segura. Tu línea principal no cambia.", createCopy: "Crear versión", errBranch: "Usa letras, números, puntos, guiones y diagonales, y empieza con una letra o un número.", createdN: "Creada {nm}.",
      getLatest: "Obtener lo último", upToDate: "Ya está al día.", change1: "Llegó 1 cambio nuevo.", changeN: "Llegaron {n} cambios nuevos.", latestCame: "Lo último de GitHub ya está aquí.",
      latestKept: "Los archivos que ya estaban aquí y difieren de los de GitHub se dejaron como estaban.", latestApart: "La copia de trabajo en la que estás no se cambió.",
      workCopy: "Copia de trabajo", theWorkCopy: "la copia de trabajo", undoQ: "¿Deshacer \"{s}\"?", undoBody: "Esto agrega un paso nuevo que revierte {sha} en {branch}. No se borra nada: el paso anterior se queda en el historial.", yesUndo: "Sí, deshacer {sha}",
      hideCh: "Ocultar cambios", seeCh: "Ver cambios", undoThis: "Deshacer esto", noHistory: "Aún no hay historial", noHistorySub: "Cada cambio guardado aparece aquí, el más reciente primero.", undidN: "Se deshizo {sha} con un paso nuevo.",
      forRef: "Para {ref}", openIn: "Abrir {name} en una pestaña nueva", noChecks: "Aún no hay revisiones", noChecksSub: "Cuando GitHub ejecute pruebas sobre tu cambio, los resultados aparecerán aquí.", checkAgain: "Revisar de nuevo",
      k_build: "Compilación", k_run: "Ejecución", whichLog: "Qué registro", keepRef: "Seguir actualizando", newLines: "Líneas nuevas cada pocos segundos", buildLog: "Registro de compilación", runLog: "Registro de ejecución", nothingLogged: "Aún no hay nada en el registro",
      buildOut: "Aquí aparece la salida de la compilación y la publicación.", botsDid: "Aquí aparece lo que hicieron tus Bots en este proyecto.", copyLog: "Copiar registro", refresh: "Actualizar", secretsHidden: "Los secretos se ocultan en cada línea.",
      whereYou: "Dónde estás", top: "Inicio", searchCode: "Buscar en el código", searchPh: "Una palabra o unas cuantas", search: "Buscar", searchFail: "La búsqueda no funcionó", match1: "{c} coincidencia", matchN: "{c} coincidencias", file1: "1 archivo", fileN: "{n} archivos",
      matchesIn: "{m} en {f}", noMatches: "Sin coincidencias", forQ: "Para \"{q}\"", clearSearch: "Borrar búsqueda", nothingFound: "No se encontró nada", tryShort: "Prueba una palabra más corta. La búsqueda ignora las mayúsculas y omite los archivos secretos.",
      lineN: "Línea {n}", showingFirst: "Se muestran los primeros {n}. Busca algo más exacto para ver el resto.", backResults: "Volver a los resultados", backFiles: "Volver a los archivos", notText: "Esto no es un archivo de texto", onlyText: "Aquí solo se pueden abrir archivos de texto.",
      matchLine: "La coincidencia está en la línea {n}, marcada en el cuadro.", reloadFile: "Recargar este archivo", contents: "Contenido", saveQ: "¿Guardar {path}?",
      saveBody: "Esto reemplaza el archivo de la copia del repositorio con lo que hay en el cuadro. Los Bots verán la versión nueva de inmediato. Una vez guardado, puedes deshacerlo desde Historial.", yesSave: "Sí, guardar {name}", saveFile: "Guardar archivo", discard: "Descartar ediciones",
      shortcut: "Un acceso directo. No se abre aquí.", emptyFolder: "Esta carpeta está vacía", nothingHere: "No hay nada que mostrar aquí.", noSecretFiles: "Los archivos secretos, como .env, nunca se muestran ni se guardan aquí.", savedPath: "Guardado {path}.",
      end_exit: "La terminal terminó.", end_idle: "Se cerró sola después de 15 minutos sin escribir.", end_stop: "La detuviste.", end_gone: "La sesión ya no existe.", sessEnded: "La sesión terminó.",
      alreadyOpen: "Ya hay una terminal abierta para este proyecto. Detenla primero.", noLive: "No se pudo abrir una terminal en vivo aquí.", noAnswer: "La terminal en vivo no respondió. Abajo puedes ejecutar un comando a la vez.",
      noLiveOne: "No se pudo abrir una terminal en vivo aquí. Abajo puedes ejecutar un comando a la vez.", dropped: "Se cortó la conexión.", p_live: "En vivo", p_connecting: "Conectando", p_ended: "Terminó", p_blocked: "No disponible", p_idle: "Sin iniciar",
      oneCmdNote: "Ejecuta un comando a la vez, empezando en la copia del repositorio. Sin programas que esperen a que escribas.", command: "Comando", running: "Ejecutando…", run: "Ejecutar", notRun: "No se ejecutó", done: "Listo", exitN: "Salida {n}",
      outputOf: "Salida de {cmd}", noOutput: "(sin salida)", earlierCmds: "Comandos anteriores", doneL: "listo", exitL: "salida {n}", useAgain: "Usar de nuevo", noCmds: "Aún no hay comandos", noCmdsSub: "Escribe uno arriba. Los que ejecutes aparecen aquí.",
      reconnect: "Reconectar", startTerm: "Iniciar terminal", oneInstead: "Ejecutar un comando en su lugar", m_files: "Archivos", m_terminal: "Terminal", m_history: "Historial", m_activity: "Actividad", g_prs: "Propuestas", g_changes: "Cambios", g_versions: "Versiones", g_checks: "Revisiones", g_log: "Registro", g_cost: "Costo", termNote: "Esta terminal puede llegar a todo lo que la app alcanza en este servidor. Las claves se ocultan al imprimirse. Se cierra a los 15 minutos sin escribir.",
      liveTerm: "Terminal en vivo", typeBelow: "Escribe abajo y presiona Enter", openingShell: "Abriendo la terminal…", termOut: "Salida de la terminal", typeCmd: "Escribe un comando", send: "Enviar", interrupt: "Interrumpir",
      stopQ: "¿Detener esta terminal?", stopBody: "Esto termina la terminal y todo lo que inició, como un servidor que dejaste corriendo. Los archivos que guardaste se quedan como están.", yesStop: "Sí, detener la terminal", stop: "Detener", connectingDots: "Conectando…",
      pickEarlier: "Elige una versión anterior. No se borra nada: volver atrás agrega una versión nueva.", vNamed: "versión de {target} de {when}", vPlain: "versión de {when}", anEarlier: "una fecha anterior", noGoBack: "No es posible volver a esta versión.",
      newest: " · la más reciente", goGhMain: "Esto pone los archivos de esa versión en la línea principal de GitHub, encima de todo lo que hay ahora. No se borra nada. Si tu sitio está vinculado a GitHub, sale en vivo.", goQ: "¿Volver a la {nm}?", goGh: "Esto sube una rama nueva a GitHub que deshace todo lo posterior a esa versión. Tu historial se conserva y no se sobrescribe nada.",
      goOther: "Esto le pide a {to} que vuelva a poner esa versión en vivo. Las versiones más nuevas se conservan.", yesGo: "Sí, volver a esta versión", goThis: "Volver a esta versión", nothingSent: "Aún no se ha enviado nada",
      nothingSentSub: "Después de publicar, cada versión aparece aquí para que puedas volver a ella.", pvLinks: "Enlaces de vista previa", noPvLinks: "Aún no hay enlaces de vista previa", noPvLinksSub: "Aquí aparece un enlace para ver un cambio antes de que salga.", goneDone: "Listo. Se registró una versión nueva.", goneMain: "Listo. La versión anterior ya está en la línea principal de GitHub.",
      botChanges: "Cambios que hicieron los Bots", changedFile: "cambió un archivo", workCopyB: " · copia de trabajo {b}", stillRunning: "Sigue en curso", underMin: "Menos de un minuto", minN: "{m} min", run1: "En esta ejecución", runN: "En estas {n} ejecuciones",
      tokens: "{n} tokens", eachRun: "Cada ejecución", noRuns: "Aún no hay ejecuciones", noRunsSub: "Cuando tus Bots trabajen en este proyecto, cada ejecución y su costo aparecerán aquí.", underHood: "Por dentro", showDetails: "Mostrar detalles",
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
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch { /* private window */ } },
  };
  const base = (p) => `/api/vc/projects/${encodeURIComponent(p.id)}`;
  const q = (o) => { const s = Object.entries(o).filter(([, v]) => v !== "" && v != null).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join("&"); return s ? `?${s}` : ""; };
  const fail = (err) => (err && err.message && !/^HTTP \d+/.test(err.message) ? err.message : t("fail"));
  const num = (n) => (Number(n) || 0);
  const money = (n) => "$" + num(n).toFixed(2);
  const short = (s) => String(s || "").slice(0, 7);
  const whenSec = (t) => { if (!t) return ""; const d = new Date(typeof t === "number" && t < 1e12 ? t * 1000 : t); return isNaN(d) ? String(t) : d.toLocaleString(lang() === "es" ? "es-MX" : undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit", second: "2-digit" }); };
  const when = (t) => { if (!t) return ""; const d = new Date(typeof t === "number" && t < 1e12 ? t * 1000 : t); return isNaN(d) ? String(t) : d.toLocaleString(lang() === "es" ? "es-MX" : undefined, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" }); };
  const list = (d, key) => (Array.isArray(d) ? d : d && Array.isArray(d[key]) ? d[key] : []);
  const botName = (id) => (MB.bot && id && MB.bot(id) ? MB.bot(id).name : id || t("aBot"));
  // Last line of defence: the server already hides secrets; mask the usual token shapes again.
  const mask = (t) => String(t == null ? "" : t).replace(/\b(ghp_|ghs_|github_pat_|sk-|AKIA)[A-Za-z0-9_\-]{6,}/g, "$1••••").replace(/\beyJ[A-Za-z0-9_\-]{10,}(\.[A-Za-z0-9_\-]+)*/g, "eyJ••••");

  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">${d}</svg>`;
  const I = {
    back: ic('<path d="M15 6l-6 6 6 6"/>'),
    chev: ic('<path d="M9 6l6 6-6 6"/>'),
    copy: ic('<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>'),
    refresh: ic('<path d="M20 12a8 8 0 1 1-2.34-5.66M20 4v5h-5"/>'),
    ext: ic('<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>'),
    folder: ic('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
    file: ic('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5"/>'),
  };

  // The tabs. `label` is the beginner word; `tech` is the small second line shown under the heading.
  // Four sections now (Rob, Nov 26 mockup): Files, Terminal, History (Proposals | Changes | Versions | Checks), Activity (Log | Cost).
  // Each of the nine old panels is unchanged inside; `PANEL` names one for its heading.
  const SUB_IDS = ["files", "terminal", "history", "activity"];
  const GROUPS = { history: [["prs", "g_prs"], ["history", "g_changes"], ["branches", "g_versions"], ["checks", "g_checks"]], activity: [["logs", "g_log"], ["runs", "g_cost"]] };
  const PANEL = (id) => ({ id, label: t(`s_${id}`), title: t(`st_${id}`), tech: t(`te_${id}`) });
  const subs = () => SUB_IDS.map((id) => ({ id, label: t(`m_${id}`), title: t(`m_${id}`), tech: "" }));

  // ---- shared pieces ----
  const wait = () => `<div class="ch-empty" role="status"><b>${esc(t("loading"))}</b></div>`;
  const problem = (msg) => `<div class="ch-empty" role="alert"><b>${esc(t("couldNot"))}</b><span class="ch-sub">${esc(msg)}</span><button type="button" class="mb-btn" data-act="retry">${esc(t("tryAgain"))}</button></div>`;
  const empty = (t, s, btn) => `<div class="ch-empty"><b>${esc(t)}</b><span class="ch-sub">${esc(s)}</span>${btn || ""}</div>`;
  const msg = (t) => (t ? `<div class="ch-msg" role="alert">${esc(t)}</div>` : "");
  const lab = (t) => `<div class="ch-lab">${esc(t)}</div>`;
  const pill = (t, kind) => `<span class="ch-pill${kind ? " " + kind : ""}">${esc(t)}</span>`;
  const head = (s, tools) => tools ? `<div class="ch-hrow"><div class="ch-hl"><h2 class="ch-h">${esc(s.title)}</h2><div class="ch-sub ch-tech">${esc(s.tech)}</div></div><div class="ch-hr">${tools}</div></div>` : `<h2 class="ch-h">${esc(s.title)}</h2><div class="ch-sub ch-tech">${esc(s.tech)}</div>`;
  const STATE = { success: ["ck_passed", "ok"], passed: ["ck_passed", "ok"], ok: ["ck_passed", "ok"], failure: ["ck_failed", "bad"], failed: ["ck_failed", "bad"], error: ["ck_failed", "bad"], pending: ["ck_running", ""], running: ["ck_running", ""], queued: ["ck_waiting", ""], none: ["ck_none", ""], neutral: ["ck_skipped", ""], skipped: ["ck_skipped", ""] };
  const statePill = (st) => { const m = STATE[String(st || "none").toLowerCase()]; return m ? pill(t(m[0]), m[1]) : pill(String(st), ""); };

  // A confirm step: says exactly what will happen, then Yes or Cancel. `danger` colours the yes button.
  const confirmBox = (o) => `<div class="ch-confirm" role="alertdialog" aria-labelledby="ch-cf-t" aria-describedby="ch-cf-d">
    <div class="ch-cf-t" id="ch-cf-t">${esc(o.title)}</div><div class="ch-cf-d" id="ch-cf-d">${esc(o.body)}</div>
    <div class="ch-btns"><button type="button" class="mb-btn ${o.danger ? "danger" : "primary"}" data-act="${esc(o.yes)}" ${o.busy ? "disabled" : ""}>${esc(o.yesLabel)}</button><button type="button" class="mb-btn" data-act="cf-no">${esc(t("cancel"))}</button></div></div>`;

  // A diff: signs as well as colour, so it reads without colour.
  const diff = (patch) => {
    const lines = String(patch || "").split("\n");
    if (!String(patch || "").trim()) return `<div class="ch-pad ch-sub">${esc(t("noReadable"))}</div>`;
    return `<div class="ch-diff" role="group" aria-label="${esc(t("chFile"))}">${lines.filter((l) => !/^(diff --git|index |--- |\+\+\+ )/.test(l)).map((l) => {
      const k = l.startsWith("@@") ? "hunk" : l.startsWith("+") ? "add" : l.startsWith("-") ? "del" : "ctx";
      const sg = k === "add" ? "+" : k === "del" ? "−" : "";
      return `<div class="ch-dl ${k}"><span class="ch-sg" aria-hidden="true">${sg}</span><span class="ch-lt">${esc(k === "hunk" ? l : l.slice(1) || " ")}</span>${k === "add" ? `<span class="ch-vh">${esc(t("addedC"))}</span>` : k === "del" ? `<span class="ch-vh">${esc(t("removedC"))}</span>` : ""}</div>`;
    }).join("")}</div>`;
  };
  const fileList = (files, open, act) => `<div class="d-card ch-card">${files.map((f) => `<div class="ch-file"><button type="button" class="ch-frow" data-act="${act}" data-path="${esc(f.path)}" aria-expanded="${open.has(f.path)}"><span class="ch-chev${open.has(f.path) ? " open" : ""}">${I.chev}</span><span class="ch-fpath">${esc(f.path)}</span><span class="ch-pm"><span class="ch-pa">+${num(f.added)}</span><span class="ch-pd">−${num(f.removed)}</span></span></button>${open.has(f.path) ? diff(f.patch) : ""}</div>`).join("")}</div>`;
  const copyText = async (txt) => { try { await navigator.clipboard.writeText(txt); MB.toast?.(t("copied")); return true; } catch { MB.toast?.(t("cantCopy")); return false; } };

  // A preview address is shown only when it is a plain https link. No preview is said plainly, never hidden.
  const safeUrl = (u) => (typeof u === "string" && /^https:\/\/[^\s"'<>]+$/.test(u) ? u : "");
  const previewLine = (p, label) => {
    const u = safeUrl(p && p.preview && p.preview.url);
    return u
      ? `<a class="ch-prev ch-link" href="${esc(u)}" target="_blank" rel="noopener noreferrer" aria-label="${esc(t("openPvOf", { label }))}">${I.ext}<span>${esc(t("preview"))}</span></a>`
      : `<span class="ch-prev ch-sub">${esc(t("noPreview"))}</span>`;
  };

  // "Open in my editor": deep links the server built from the clone address. Only those exact shapes are used; no token is ever in one.
  const INFO = {};
  const linkOk = (u, scheme) => { if (typeof u !== "string" || !u.startsWith(`${scheme}://vscode.git/clone?url=`)) return ""; let t = ""; try { t = decodeURIComponent(u.slice(`${scheme}://vscode.git/clone?url=`.length)); } catch { return ""; } return /^https:\/\/[^\s@]+$/.test(t) ? u : ""; };
  const cloneOk = (c) => (typeof c === "string" && /^git clone https:\/\/[^\s@]+$/.test(c) ? c : "");
  const editorInfo = async (project) => {
    if (project.editor_links !== undefined) return project;
    if (INFO[project.id]) return INFO[project.id];
    try { INFO[project.id] = await MB.api("GET", base(project)); } catch { INFO[project.id] = { editor_links: null }; }
    return INFO[project.id];
  };
  function editorMenu(s, project) {
    const st = { open: false, info: project.editor_links !== undefined ? project : null };
    const links = () => { const l = st.info && st.info.editor_links; return l && typeof l === "object" ? { vs: linkOk(l.vscode, "vscode"), cu: linkOk(l.cursor, "cursor"), cc: cloneOk(l.clone_command) } : null; };
    return {
      async load() { if (!st.info) { st.info = await editorInfo(project); s.draw(); } },
      html() {
        if (!st.info) return "";
        const l = links();
        if (!l || !(l.vs || l.cu || l.cc)) return `<div class="ch-pad ch-sub">${esc(t("edNeeds"))}</div>`;
        return `<div class="ch-btns"><button type="button" class="mb-btn" data-act="ed-menu" aria-haspopup="menu" aria-expanded="${st.open}">${I.ext}<span>${esc(t("edOpen"))}</span></button></div>
          ${st.open ? `<div class="d-card ch-card ch-menu" role="menu" aria-label="${esc(t("edOpen"))}">
            ${l.vs ? `<a class="ch-row ch-mi" role="menuitem" href="${esc(l.vs)}" data-act="ed-pick"><span class="ch-grow"><span class="ch-t">${esc(t("edVs"))}</span><span class="ch-sub">${esc(t("edVsSub"))}</span></span></a>` : ""}
            ${l.cu ? `<a class="ch-row ch-mi" role="menuitem" href="${esc(l.cu)}" data-act="ed-pick"><span class="ch-grow"><span class="ch-t">${esc(t("edCu"))}</span><span class="ch-sub">${esc(t("edCuSub"))}</span></span></a>` : ""}
            ${l.cc ? `<button type="button" class="ch-row ch-mi" role="menuitem" data-act="ed-copy"><span class="ch-grow"><span class="ch-t">${esc(t("edCopy"))}</span><span class="ch-sub">${esc(t("edCopySub"))}</span></span>${I.copy}</button>` : ""}</div>` : ""}`;
      },
      click(a) {
        if (a === "ed-menu") { st.open = !st.open; s.draw(); return true; }
        if (a === "ed-pick") { setTimeout(() => { st.open = false; s.draw(); }, 50); return true; }
        if (a === "ed-copy") { const l = links(); if (l && l.cc) copyText(l.cc); st.open = false; s.draw(); return true; }
        return false;
      },
      key(e) { if (e.key === "Escape" && st.open) { st.open = false; s.draw(); const b = s.root.querySelector('[data-act="ed-menu"]'); if (b) b.focus(); } },
    };
  }

  // One panel = one root div, one draw, one click and one input handler (same shape as code-parts.js).
  function panel(box, project, sub, make) {
    const root = document.createElement("div");
    root.className = "ch-panel";
    box.replaceChildren(root);
    const s = { root, project, data: null, loadErr: "", error: "", status: "", busy: false, timers: [], cleanup: [] };
    s.draw = () => {
      if (!root.isConnected) return;
      const keep = document.activeElement && root.contains(document.activeElement) ? document.activeElement : null;
      const key = keep && (keep.id || keep.dataset.keep);
      const pos = keep && keep.selectionStart != null ? [keep.selectionStart, keep.selectionEnd] : null;
      const top = root.closest(".vx-abody, .ch-scroll");
      const y = top ? top.scrollTop : 0;
      const tools = m.headTools ? m.headTools() : "";
      root.innerHTML = s.loadErr ? `${head(sub)}${problem(s.loadErr)}` : s.data ? `${head(sub, tools)}${m.render()}` : `${head(sub)}${wait()}`;
      if (top) top.scrollTop = y;
      if (key) { const n = root.querySelector(`[id="${CSS.escape(key)}"], [data-keep="${CSS.escape(key)}"]`); if (n) { n.focus({ preventScroll: true }); if (pos) try { n.setSelectionRange(pos[0], pos[1]); } catch { /* fine */ } } }
      if (m.after) m.after();
    };
    s.load = async () => {
      s.loadErr = "";
      try { s.data = await m.load(); } catch (err) { s.loadErr = fail(err); }
      s.draw();
    };
    s.act = async (fn, ok) => {
      if (s.busy) return;
      s.busy = true; s.error = ""; s.status = ""; s.draw();
      try { await fn(); s.status = ok || ""; } catch (err) { s.error = fail(err); s.errStatus = err && err.status; }
      s.busy = false; s.draw();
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
    root.addEventListener("submit", (e) => { e.preventDefault(); if (m.submit) m.submit(e); });
    s.stop = () => { s.timers.forEach(clearInterval); s.cleanup.forEach((f) => { try { f(); } catch { /* closing */ } }); };
    s.draw();
    s.load();
    return s;
  }
  const api = (project, method, path, body) => MB.api(method, `${base(project)}/${path}`, body);

  // =============================================================== Proposals (pull requests)
  const NEXT = {};   // per project: a branch the Deploy tab wants a proposal for
  function prs(box, project, sub) {
    return panel(box, project, sub, (s) => {
      let filter = "open", sel = null, detail = null, detailErr = "", openFiles = new Set(), cf = null, method = "squash", comment = "", showNew = false, nf = { title: "", body: "", head: "", base: "" }, branches = [], refusal = "";
      const METHOD = { squash: 1, merge: 1, rebase: 1 };
      const mw = (k, i) => t(`${i ? "mtd" : "mth"}_${k}`);
      const cap = (x) => x[0].toUpperCase() + x.slice(1) + ".";
      const loadList = async () => list(await api(project, "GET", `prs${q({ state: filter })}`), "prs");
      const loadOne = async (n) => { detail = null; detailErr = ""; s.draw(); try { detail = await api(project, "GET", `prs/${n}`); } catch (err) { detailErr = fail(err); } s.draw(); };
      const openNew = async (want) => {
        showNew = true;
        try { const d = await api(project, "GET", "git/branches"); branches = list(d, "branches").map((x) => x.name); } catch { branches = []; }
        // The sent branch lives on GitHub; the copy may not list it, so it is added to the choices.
        if (want && !branches.includes(want)) branches = [want, ...branches];
        nf = { title: want ? t("putLive", { b: want }) : "", body: "", head: want || branches.find((x) => !/^(main|master)$/.test(x)) || branches[0] || "", base: branches.find((x) => /^(main|master)$/.test(x)) || branches[0] || "" };
        s.draw();
      };
      return {
        load: async () => {
          const want = NEXT[project.id]; delete NEXT[project.id];
          let items;
          try { items = await loadList(); } catch (err) { if (!want) throw err; items = []; }   // the form can still open
          if (want) {
            // The branch the deploy just sent: its proposal if there is one, else the form to open one.
            const have = items.find((p) => (p.head || p.branch) === want && (!p.state || p.state === "open"));
            if (have) { sel = num(have.number); cf = null; refusal = ""; loadOne(sel); } else { setTimeout(() => openNew(want), 0); }
          }
          return { items };
        },
        render() {
          if (showNew) return this.newForm();
          if (sel != null) return this.one();
          const rows = s.data.items.map((p) => `<div class="ch-item"><button type="button" class="ch-row ch-pick" data-act="open" data-n="${num(p.number)}"><span class="ch-grow"><span class="ch-t">${esc(p.title)}</span><span class="ch-sub">${esc(t("prRow", { n: num(p.number), head: p.head || p.branch || "", base: p.base || "main" }))}${p.author ? ` · ${esc(botName(p.author))}` : ""}</span></span>${p.state && p.state !== "open" ? pill(p.state === "merged" ? t("merged") : t("closed")) : statePill(p.checks && p.checks.state ? p.checks.state : p.checks)}<span class="ch-chev">${I.chev}</span></button><div class="ch-prevrow">${previewLine(p, t("proposalN", { n: num(p.number) }))}</div></div>`).join("");
          return `${msg(s.error)}
          <div class="ch-seg ch-three" role="radiogroup" aria-label="${esc(t("show"))}">${[["open", "f_open"], ["closed", "f_closed"], ["all", "f_all"]].map(([k, l]) => `<button type="button" role="radio" aria-checked="${filter === k}" class="ch-opt${filter === k ? " on" : ""}" data-act="filter" data-k="${k}">${esc(t(l))}</button>`).join("")}</div>
          ${rows ? `<div class="d-card ch-card">${rows}</div>` : empty(filter === "open" ? t("noOpenPr") : t("nothingYet"), t("prEmptySub"))}
          <div class="ch-btns"><button type="button" class="mb-btn" data-act="new">${esc(t("propose"))}</button></div>`;
        },
        newForm() {
          const opts = (v) => branches.map((b) => `<option value="${esc(b)}"${b === v ? " selected" : ""}>${esc(b)}</option>`).join("");
          return `${msg(s.error)}<button type="button" class="ch-back" data-act="back">${I.back}${esc(t("allProps"))}</button>
          <div class="d-card ch-card"><div class="ch-form">
            <label class="ch-lab in" for="ch-nt">${esc(t("title"))}</label><input class="mb-input" id="ch-nt" autocomplete="off" maxlength="200" value="${esc(nf.title)}" />
            <label class="ch-lab in" for="ch-nb">${esc(t("whatChanges"))}</label><textarea class="mb-input ch-ta" id="ch-nb" rows="4" maxlength="4000">${esc(nf.body)}</textarea>
            <label class="ch-lab in" for="ch-nh">${esc(t("takeFrom"))}<span class="ch-sub">${esc(t("headBr"))}</span></label><select class="mb-input" id="ch-nh">${opts(nf.head)}</select>
            <label class="ch-lab in" for="ch-nbase">${esc(t("putInto"))}<span class="ch-sub">${esc(t("baseBr"))}</span></label><select class="mb-input" id="ch-nbase">${opts(nf.base)}</select>
            <button type="button" class="mb-btn primary" data-act="new-go" ${s.busy ? "disabled" : ""}>${esc(t("openProposal"))}</button></div></div>`;
        },
        one() {
          if (detailErr) return `<button type="button" class="ch-back" data-act="back">${I.back}${esc(t("allProps"))}</button>${problem(detailErr)}`;
          if (!detail) return `<button type="button" class="ch-back" data-act="back">${I.back}${esc(t("allProps"))}</button>${wait()}`;
          const p = detail, isOpen = !p.state || p.state === "open", files = list(p.files, "files"), comments = list(p.comments_list || p.comments, "comments");
          if (p.head == null && p.branch != null) p.head = p.branch;
          const canMerge = p.can_merge !== false && p.mergeable !== false;
          const why = p.can_merge === false ? (p.merge_reason || t("cantMerge")) : p.mergeable === false ? (p.merge_reason || t("clash")) : "";
          const chk = p.checks && typeof p.checks === "object" ? p.checks : { state: p.checks };
          const mergeBlock = !isOpen ? `<div class="ch-pad">${pill(p.state === "merged" ? t("merged") : t("closed"))}</div>` : cf
            ? confirmBox({ title: t("mergeT", { n: p.number, title: p.title }), body: `${cf.override ? t("skipSafe") : ""}${t("mergeBody", { head: p.head, base: p.base || "main", m: mw(method, 0).toLowerCase(), d: mw(method, 1) })}`, yes: "merge-yes", yesLabel: cf.override ? t("yesMergeAny", { n: p.number }) : t("yesMerge", { n: p.number }), busy: s.busy, danger: !!cf.override })
            : `<div class="ch-seg ch-three" role="radiogroup" aria-label="${esc(t("howMerge"))}">${Object.keys(METHOD).map((k) => `<button type="button" role="radio" aria-checked="${method === k}" class="ch-opt${method === k ? " on" : ""}" data-act="method" data-k="${k}">${esc(mw(k, 0))}</button>`).join("")}</div>
              <div class="ch-pad ch-sub">${esc(cap(mw(method, 1)))}</div>
              ${why ? `<div class="ch-pad ch-why" id="ch-why">${esc(why)}</div>` : ""}
              ${refusal ? `<div class="ch-pad ch-why" role="alert">${esc(refusal)}</div><div class="ch-btns ch-padb"><button type="button" class="mb-btn danger" data-act="merge-override">${esc(t("mergeAny"))}</button></div>` : ""}
              <div class="ch-btns ch-padb"><button type="button" class="mb-btn primary" data-act="merge" ${!canMerge || s.busy ? "disabled" : ""} ${why ? 'aria-describedby="ch-why"' : ""}>${esc(t("mergeThis"))}</button></div>`;
          return `${msg(s.error)}${s.status ? `<div class="ch-status" role="status">${esc(s.status)}</div>` : ""}<button type="button" class="ch-back" data-act="back">${I.back}${esc(t("allProps"))}</button>
          <div class="ch-title">${esc(p.title)}</div><div class="ch-sub ch-tech">${esc(t("prLine", { n: num(p.number), head: p.head || "", base: p.base || "main" }))}${p.author ? ` · ${esc(botName(p.author))}` : ""}</div>
          ${p.body ? `<div class="ch-body">${esc(p.body)}</div>` : ""}
          <div class="d-card ch-card"><div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(t("checks"))}</span><span class="ch-sub">${esc(chk.summary || chk.note || t("autoTests"))}</span></span>${statePill(chk.state)}</div>
            <div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(t("preview"))}</span><span class="ch-sub">${safeUrl(p.preview && p.preview.url) ? esc(t("lookBefore")) : esc((p.preview && p.preview.note) || t("noPreview"))}</span></span>${safeUrl(p.preview && p.preview.url) ? previewLine(p, t("proposalN", { n: num(p.number) })) : ""}</div></div>
          ${lab(t("filesChanged", { n: files.length }))}
          ${files.length ? fileList(files, openFiles, "pfile") : `<div class="d-card ch-card">${empty(t("noFiles"), t("noFilesSub"))}</div>`}
          ${lab(t("comments", { n: comments.length }))}
          <div class="d-card ch-card">${comments.map((c) => `<div class="ch-row ch-cm"><span class="ch-grow"><span class="ch-sub">${esc(botName(c.author))}${c.created ? ` · ${esc(when(c.created))}` : ""}</span><span class="ch-t ch-plain">${esc(c.body)}</span></span></div>`).join("") || `<div class="ch-pad ch-sub">${esc(t("noComments"))}</div>`}
            <div class="ch-form"><label class="ch-lab in" for="ch-cmt">${esc(t("addComment"))}</label><textarea class="mb-input ch-ta" id="ch-cmt" rows="3" maxlength="4000">${esc(comment)}</textarea><button type="button" class="mb-btn" data-act="comment" ${s.busy || !comment.trim() ? "disabled" : ""}>${esc(t("sendComment"))}</button></div></div>
          ${lab(isOpen ? t("mergeW") : t("statusW"))}
          <div class="d-card ch-card">${mergeBlock}</div>`;
        },
        async click(a, b) {
          if (a === "filter") { filter = b.dataset.k; s.data = null; s.draw(); return s.load(); }
          if (a === "open") { sel = num(b.dataset.n); openFiles = new Set(); cf = null; refusal = ""; s.error = ""; s.status = ""; return loadOne(sel); }
          if (a === "back") { sel = null; showNew = false; detail = null; cf = null; s.error = ""; s.data = null; s.draw(); return s.load(); }
          if (a === "pfile") { const p = b.dataset.path; openFiles.has(p) ? openFiles.delete(p) : openFiles.add(p); return s.draw(); }
          if (a === "method") { method = b.dataset.k; return s.draw(); }
          if (a === "merge") { cf = { override: false }; return s.draw(); }
          if (a === "merge-override") { cf = { override: true }; return s.draw(); }
          if (a === "cf-no") { cf = null; return s.draw(); }
          if (a === "merge-yes") {
            const n = sel, o = cf && cf.override;
            await s.act(async () => {
              try { await api(project, "POST", `prs/${n}/merge`, { method, confirm: n, ...(o ? { override: true } : {}) }); } catch (err) { cf = null; refusal = err && err.status === 409 ? fail(err) : ""; throw err; }
              cf = null; refusal = "";
              detail = await api(project, "GET", `prs/${n}`);
            }, t("mergedN", { n }));
            return;
          }
          if (a === "comment") { const n = sel, text = comment.trim(); return s.act(async () => { await api(project, "POST", `prs/${n}/comment`, { body: text }); comment = ""; detail = await api(project, "GET", `prs/${n}`); }, t("commentSent")); }
          if (a === "new") return openNew("");
          if (a === "new-go") {
            if (!nf.title.trim()) { s.error = t("needTitle"); return s.draw(); }
            if (nf.head === nf.base) { s.error = t("twoDiff"); return s.draw(); }
            return s.act(async () => { const r = await api(project, "POST", "prs", { title: nf.title.trim(), body: nf.body, head: nf.head, base: nf.base }); showNew = false; s.data = { items: await loadList() }; if (r && r.number) { sel = num(r.number); detail = await api(project, "GET", `prs/${sel}`); } }, t("propOpened"));
          }
        },
        input(t) {
          if (t.id === "ch-cmt") { const was = !comment.trim(); comment = t.value; if (was !== !comment.trim()) s.draw(); }
          else if (t.id === "ch-nt") nf.title = t.value; else if (t.id === "ch-nb") nf.body = t.value; else if (t.id === "ch-nh") nf.head = t.value; else if (t.id === "ch-nbase") nf.base = t.value;
        },
      };
    });
  }

  // =============================================================== Working copies (branches)
  // "Get the latest": the server's plain facts (how many changes came in, or up to date) in the person's language. Anything else it says is shown as it is.
  const latestWords = (r) => {
    if (!r || typeof r !== "object") return "";
    const n = num(r.changes), said = typeof r.message === "string" ? r.message : "";
    if (r.state === "same") return !said || said === "Already up to date." ? t("upToDate") : said;
    if (r.landed) return t("latestCame") + (Array.isArray(r.kept) && r.kept.length ? " " + t("latestKept") : "");
    return (n === 1 ? t("change1") : n > 1 ? t("changeN", { n }) : said) + (r.moved_files === false ? " " + t("latestApart") : "");
  };

  function branches(box, project, sub) {
    return panel(box, project, sub, (s) => {
      let name = "", from = "", got = "";
      const ed = editorMenu(s, project);
      const BR = /^[A-Za-z0-9][A-Za-z0-9._\/-]{0,99}$/;
      return {
        load: async () => { const items = list(await api(project, "GET", "git/branches"), "branches"); if (!from) from = (items.find((b) => b.current) || items[0] || {}).name || ""; ed.load(); return { items }; },
        key: (e) => ed.key(e),
        headTools: () => `<button type="button" class="mb-btn sm" data-act="latest" ${s.busy ? "disabled aria-busy=\"true\"" : ""}>${I.refresh}<span>${esc(t("getLatest"))}</span></button>${got && !s.busy ? `<div class="ch-status" role="status">${esc(got)}</div>` : ""}`,
        render() {
          const it = s.data.items;
          return `${msg(s.error)}${s.status ? `<div class="ch-status" role="status">${esc(s.status)}</div>` : ""}${ed.html()}
          ${it.length ? `<div class="d-card ch-card">${it.map((b) => `<div class="ch-row"><span class="ch-grow"><span class="ch-t ch-code">${esc(b.name)}</span><span class="ch-sub">${esc(t("brAB", { a: num(b.ahead), b: num(b.behind) }))}${(b.last || b.last_commit) ? ` · ${esc((b.last || b.last_commit).subject || "")}` : ""}</span></span>${b.current ? pill(t("inUse"), "ok") : ""}</div>`).join("")}</div>` : empty(t("noCopies"), t("noCopiesSub"))}
          ${lab(t("startCopy"))}
          <div class="d-card ch-card"><div class="ch-form"><label class="ch-lab in" for="ch-bn">${esc(t("name"))}</label><input class="mb-input ch-codein" id="ch-bn" autocomplete="off" autocapitalize="off" spellcheck="false" maxlength="100" placeholder="${esc(t("brPh"))}" value="${esc(name)}" />
            <label class="ch-lab in" for="ch-bf">${esc(t("startFrom"))}</label><select class="mb-input" id="ch-bf">${it.map((b) => `<option value="${esc(b.name)}"${b.name === from ? " selected" : ""}>${esc(b.name)}</option>`).join("")}</select>
            <div class="ch-sub">${esc(t("sideCopy"))}</div>
            <button type="button" class="mb-btn" data-act="make" ${s.busy ? "disabled" : ""}>${esc(t("createCopy"))}</button></div></div>`;
        },
        click(a) {
          if (ed.click(a)) return;
          if (a === "latest") {
            got = "";
            let said = "";
            return s.act(async () => { said = latestWords(await api(project, "POST", "git/latest", {})); s.data = await this.load(); }, "").then(() => { if (!s.error && said) { got = said; s.draw(); } });
          }
          if (a === "make") {
            if (!BR.test(name) || /\.\.|\/\/|\.lock$|\/$/.test(name)) { s.error = t("errBranch"); return s.draw(); }
            const nm = name; return s.act(async () => { await api(project, "POST", "git/branch", { name: nm, from }); name = ""; s.data = await this.load(); }, t("createdN", { nm }));
          }
        },
        input(t) { if (t.id === "ch-bn") name = t.value; else if (t.id === "ch-bf") from = t.value; },
      };
    });
  }

  // =============================================================== History (commits, Revert)
  function history(box, project, sub) {
    return panel(box, project, sub, (s) => {
      let branch = "", open = null, one = {}, cf = null, brs = [];
      const loadLog = async () => list(await api(project, "GET", `git/log${q({ branch, limit: 30 })}`), "commits");
      return {
        load: async () => { try { brs = list(await api(project, "GET", "git/branches"), "branches"); } catch { brs = []; } if (!branch) branch = (brs.find((b) => b.current) || brs[0] || {}).name || ""; return { items: await loadLog() }; },
        render() {
          const it = s.data.items;
          return `${msg(s.error)}${s.status ? `<div class="ch-status" role="status">${esc(s.status)}</div>` : ""}
          ${brs.length > 1 ? `<label class="ch-lab in pad" for="ch-hb">${esc(t("workCopy"))}</label><div class="ch-pad0"><select class="mb-input" id="ch-hb">${brs.map((b) => `<option value="${esc(b.name)}"${b.name === branch ? " selected" : ""}>${esc(b.name)}</option>`).join("")}</select></div>` : ""}
          ${it.length ? `<div class="d-card ch-card">${it.map((c) => {
            const sha = c.sha || c.short, isOpen = open === sha, d = one[sha];
            return `<div class="ch-item"><div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(c.subject)}</span><span class="ch-sub"><span class="ch-code">${esc(c.short || short(c.sha))}</span> · ${esc(c.author || "")} · ${esc(when(c.date))}</span></span></div>
              ${cf === sha ? confirmBox({ title: t("undoQ", { s: c.subject }), body: t("undoBody", { sha: c.short || short(sha), branch: branch || t("theWorkCopy") }), yes: "revert-yes", yesLabel: t("yesUndo", { sha: c.short || short(sha) }), busy: s.busy }) :
              `<div class="ch-btns ch-padb"><button type="button" class="mb-btn sm" data-act="see" data-sha="${esc(sha)}" aria-expanded="${isOpen}">${esc(isOpen ? t("hideCh") : t("seeCh"))}</button><button type="button" class="mb-btn sm" data-act="revert" data-sha="${esc(sha)}">${esc(t("undoThis"))}</button></div>`}
              ${isOpen ? (d ? (d.err ? `<div class="ch-pad ch-why">${esc(d.err)}</div>` : fileList(list(d, "files"), d.open, "cfile").replace('class="d-card ch-card"', 'class="ch-inner"')) : wait()) : ""}</div>`;
          }).join("")}</div>` : empty(t("noHistory"), t("noHistorySub"))}`;
        },
        async click(a, b) {
          const sha = b.dataset.sha;
          if (a === "see") {
            if (open === sha) { open = null; return s.draw(); }
            open = sha; if (!one[sha]) { s.draw(); try { const d = await api(project, "GET", `git/commit/${encodeURIComponent(sha)}`); d.open = new Set(); one[sha] = d; } catch (err) { one[sha] = { err: fail(err), files: [], open: new Set() }; } }
            return s.draw();
          }
          if (a === "cfile") { const d = one[open], p = b.dataset.path; d.open.has(p) ? d.open.delete(p) : d.open.add(p); return s.draw(); }
          if (a === "revert") { cf = sha; return s.draw(); }
          if (a === "cf-no") { cf = null; return s.draw(); }
          if (a === "revert-yes") { const x = cf; return s.act(async () => { try { await api(project, "POST", "git/revert", { sha: x }); } finally { cf = null; } s.data = { items: await loadLog() }; }, t("undidN", { sha: short(x) })); }
        },
        input(t) { if (t.id === "ch-hb") { branch = t.value; open = null; s.data = null; s.draw(); s.load(); } },
      };
    });
  }

  // =============================================================== Checks
  function checks(box, project, sub) {
    return panel(box, project, sub, (s) => ({
      load: async () => { const d = await api(project, "GET", "checks"); return { ref: d && d.ref, items: list(d, "checks") }; },
      render() {
        const it = s.data.items;
        return `${s.data.ref ? `<div class="ch-pad ch-sub">${esc(t("forRef", { ref: s.data.ref }))}</div>` : ""}
        ${it.length ? `<div class="d-card ch-card">${it.map((c) => `<div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(c.name)}</span></span>${statePill(c.state)}${c.link && /^https:\/\//.test(c.link) ? `<a class="ch-ext" href="${esc(c.link)}" target="_blank" rel="noopener noreferrer" aria-label="${esc(t("openIn", { name: c.name }))}">${I.ext}</a>` : `<span class="ch-ext" aria-hidden="true"></span>`}</div>`).join("")}</div>` : empty(t("noChecks"), t("noChecksSub"))}
        <div class="ch-btns"><button type="button" class="mb-btn" data-act="reload">${I.refresh}<span>${esc(t("checkAgain"))}</span></button></div>`;
      },
      click(a) { if (a === "reload") { s.data = null; s.draw(); s.load(); } },
    }));
  }

  // =============================================================== Logs
  function logs(box, project, sub) {
    return panel(box, project, sub, (s) => {
      let kind = "build", live = false, timer = 0;
      const fetchLines = async () => { const d = await api(project, "GET", `logs${q({ kind, limit: 200 })}`); return Array.isArray(d && d.lines) ? d.lines.map((l) => (typeof l === "string" ? l : l.text || "")) : String((d && d.text) || "").split("\n").filter(Boolean); };
      const tick = async () => { if (!s.root.isConnected) { clearInterval(timer); return; } try { s.data = { lines: await fetchLines() }; s.error = ""; } catch (err) { s.error = fail(err); } s.draw(); };
      return {
        load: async () => ({ lines: await fetchLines() }),
        render() {
          const lines = s.data.lines.map(mask);
          return `${msg(s.error)}
          <div class="ch-seg ch-two" role="radiogroup" aria-label="${esc(t("whichLog"))}">${[["build", "k_build"], ["run", "k_run"]].map(([k, l]) => `<button type="button" role="radio" aria-checked="${kind === k}" class="ch-opt${kind === k ? " on" : ""}" data-act="kind" data-k="${k}">${esc(t(l))}</button>`).join("")}</div>
          <div class="ch-livebar"><span class="ch-grow"><span class="ch-t">${esc(t("keepRef"))}</span><span class="ch-sub">${esc(t("newLines"))}</span></span><button type="button" class="ch-sw" role="switch" aria-checked="${live}" aria-label="${esc(t("keepRef"))}" data-act="live"><i></i></button></div>
          ${lines.length ? `<pre class="ch-pre" tabindex="0" aria-label="${esc(kind === "build" ? t("buildLog") : t("runLog"))}">${esc(lines.join("\n"))}</pre>` : empty(t("nothingLogged"), kind === "build" ? t("buildOut") : t("botsDid"))}
          <div class="ch-btns"><button type="button" class="mb-btn" data-act="copy" ${lines.length ? "" : "disabled"}>${I.copy}<span>${esc(t("copyLog"))}</span></button><button type="button" class="mb-btn" data-act="reload">${I.refresh}<span>${esc(t("refresh"))}</span></button></div>
          <div class="ch-pad ch-sub">${esc(t("secretsHidden"))}</div>`;
        },
        click(a, b) {
          if (a === "kind") { kind = b.dataset.k; s.data = null; s.draw(); return s.load(); }
          if (a === "reload") return tick();
          if (a === "copy") return void copyText(s.data.lines.map(mask).join("\n"));
          if (a === "live") { live = !live; clearInterval(timer); if (live) { timer = setInterval(tick, 5000); s.timers.push(timer); } return s.draw(); }
        },
      };
    });
  }

  // =============================================================== Files (search, tree, and a plain editor)
  function files(box, project, sub) {
    return panel(box, project, sub, (s) => {
      let dir = "", file = null, text = "", cf = false, qtext = "", found = null, fromSearch = false, jump = 0;
      const ed = editorMenu(s, project);
      const join = (a, b) => (a ? `${a}/${b}` : b);
      const kindOf = (e) => e.kind || e.type;
      const loadDir = async () => { ed.load(); return { items: list(await api(project, "GET", `files/tree${q({ path: dir })}`), "entries") }; };
      const openFile = async (p, line) => { file = { path: p, loading: true }; s.draw(); try { const d = await api(project, "GET", `files/read${q({ path: p })}`); file = { path: p, sha: d.sha || d.base_sha || "", binary: !!d.binary || d.text == null, note: d.note || "", orig: d.text || "", line: line || 0 }; text = file.orig; jump = line || 0; } catch (err) { file = { path: p, err: fail(err) }; } s.draw(); };
      const crumbs = () => { const parts = dir ? dir.split("/") : []; return `<div class="ch-crumbs" aria-label="${esc(t("whereYou"))}"><button type="button" class="ch-crumb" data-act="cd" data-p="">${esc(t("top"))}</button>${parts.map((x, i) => `<span class="ch-sep" aria-hidden="true">/</span><button type="button" class="ch-crumb" data-act="cd" data-p="${esc(parts.slice(0, i + 1).join("/"))}">${esc(x)}</button>`).join("")}</div>`; };
      // The words the person typed are shown in bold inside each hit.
      const mark = (x, wd) => { const line = mask(x), i = wd ? line.toLowerCase().indexOf(wd.toLowerCase()) : -1; return i < 0 ? esc(line) : `${esc(line.slice(0, i))}<strong>${esc(line.slice(i, i + wd.length))}</strong>${esc(line.slice(i + wd.length))}`; };
      const searchBox = () => `<form class="ch-search" id="ch-sf" role="search"><label class="ch-lab in" for="ch-sq">${esc(t("searchCode"))}</label><div class="ch-cmdrow"><input class="mb-input" id="ch-sq" type="search" autocomplete="off" autocapitalize="off" spellcheck="false" maxlength="200" placeholder="${esc(t("searchPh"))}" value="${esc(qtext)}" /><button type="submit" class="mb-btn" ${found && found.loading ? "disabled" : ""}>${esc(t("search"))}</button></div></form>`;
      const results = () => {
        if (found.loading) return wait();
        if (found.err) return `<div class="ch-empty" role="alert"><b>${esc(t("searchFail"))}</b><span class="ch-sub">${esc(found.err)}</span><button type="button" class="mb-btn" data-act="search-again">${esc(t("tryAgain"))}</button></div>`;
        const hits = found.hits, nf = new Set(hits.map((h) => h.path)).size;
        const head = `<div class="ch-livebar"><span class="ch-grow"><span class="ch-t">${esc(hits.length ? t("matchesIn", { m: t(hits.length === 1 ? "match1" : "matchN", { c: `${hits.length}${found.truncated ? "+" : ""}` }), f: nf === 1 ? t("file1") : t("fileN", { n: nf }) }) : t("noMatches"))}</span><span class="ch-sub">${esc(t("forQ", { q: found.q }))}</span></span><button type="button" class="mb-btn sm" data-act="search-clear">${esc(t("clearSearch"))}</button></div>`;
        if (!hits.length) return `${head}${empty(t("nothingFound"), found.note || t("tryShort"))}`;
        return `${head}<div class="d-card ch-card">${hits.map((h) => `<button type="button" class="ch-row ch-pick ch-hit" data-act="hit" data-p="${esc(h.path)}" data-l="${num(h.line)}"><span class="ch-grow"><span class="ch-t ch-code">${esc(h.path)}</span><span class="ch-sub">${esc(t("lineN", { n: num(h.line) }))}</span><span class="ch-hline ch-code">${mark(h.text, found.q)}</span></span><span class="ch-chev">${I.chev}</span></button>`).join("")}</div>
          ${found.truncated ? `<div class="ch-pad ch-sub">${esc(t("showingFirst", { n: hits.length }))}</div>` : ""}${found.note && hits.length ? `<div class="ch-pad ch-sub">${esc(found.note)}</div>` : ""}`;
      };
      const runSearch = async () => {
        const w = qtext.trim();
        if (!w) { found = null; return s.draw(); }
        found = { loading: true, q: w, hits: [] }; s.draw();
        try { const d = await api(project, "GET", `search${q({ q: w })}`); found = { q: w, hits: list(d, "hits"), truncated: !!(d && d.truncated), note: (d && d.note) || "" }; }
        catch (err) { found = { q: w, hits: [], err: fail(err) }; }
        s.draw();
      };
      return {
        load: loadDir,
        key(e) { ed.key(e); },
        // After a draw: when a file was opened from a hit, bring that line into view and mark it.
        after() {
          if (!jump) return;
          const ta = s.root.querySelector("#ch-ed"); if (!ta) return;
          const n = jump; jump = 0;
          const lines = ta.value.split("\n"); let start = 0;
          for (let i = 0; i < Math.min(n - 1, lines.length); i++) start += lines[i].length + 1;
          const end = start + (lines[n - 1] ? lines[n - 1].length : 0);
          const lh = parseFloat(getComputedStyle(ta).lineHeight) || 20;
          ta.scrollTop = Math.max(0, (n - 3) * lh);
          try { ta.setSelectionRange(start, end); if (matchMedia("(pointer: fine)").matches) ta.focus({ preventScroll: true }); } catch { /* fine */ }
        },
        render() {
          if (file) {
            const dirty = !file.binary && !file.err && !file.loading && text !== file.orig;
            const back = `<button type="button" class="ch-back" data-act="close">${I.back}${esc(fromSearch && found ? t("backResults") : t("backFiles"))}</button>`;
            if (file.loading) return back + wait();
            if (file.err) return `${back}<div class="ch-pad ch-why" role="alert">${esc(file.err)}</div>`;
            if (file.binary) return `${back}<div class="ch-title ch-code">${esc(file.path)}</div>${empty(t("notText"), file.note || t("onlyText"))}`;
            return `${msg(s.error)}${s.status ? `<div class="ch-status" role="status">${esc(s.status)}</div>` : ""}${back}
            <div class="ch-title ch-code">${esc(file.path)}</div>
            ${file.line ? `<div class="ch-pad ch-sub">${esc(t("matchLine", { n: num(file.line) }))}</div>` : ""}
            ${s.errStatus === 409 && s.error ? `<div class="ch-btns ch-padb"><button type="button" class="mb-btn" data-act="reload-file">${esc(t("reloadFile"))}</button></div>` : ""}
            <div class="d-card ch-card"><div class="ch-form"><label class="ch-lab in" for="ch-ed">${esc(t("contents"))}</label><textarea class="mb-input ch-ed" id="ch-ed" rows="14" spellcheck="false" autocapitalize="off" wrap="off">${esc(text)}</textarea>
              ${cf ? confirmBox({ title: t("saveQ", { path: file.path }), body: t("saveBody"), yes: "save-yes", yesLabel: t("yesSave", { name: file.path.split("/").pop() }), busy: s.busy })
              : `<div class="ch-btns"><button type="button" class="mb-btn primary" data-act="save" ${dirty && !s.busy ? "" : "disabled"}>${esc(t("saveFile"))}</button><button type="button" class="mb-btn" data-act="revert-edit" ${dirty ? "" : "disabled"}>${esc(t("discard"))}</button></div>`}</div></div>`;
          }
          const it = s.data.items.slice().sort((a, b) => (kindOf(a) === kindOf(b) ? String(a.name).localeCompare(b.name) : kindOf(a) === "dir" ? -1 : 1));
          if (found) return `${searchBox()}${results()}`;
          return `${searchBox()}${ed.html()}${crumbs()}${it.length ? `<div class="d-card ch-card">${it.map((e) => kindOf(e) === "dir"
            ? `<button type="button" class="ch-row ch-pick" data-act="cd" data-p="${esc(join(dir, e.name))}"><span class="ch-ico">${I.folder}</span><span class="ch-grow"><span class="ch-t ch-code">${esc(e.name)}</span></span><span class="ch-chev">${I.chev}</span></button>`
            : kindOf(e) === "link" ? `<div class="ch-row"><span class="ch-ico">${I.file}</span><span class="ch-grow"><span class="ch-t ch-code">${esc(e.name)}</span><span class="ch-sub">${esc(t("shortcut"))}</span></span></div>`
            : `<button type="button" class="ch-row ch-pick" data-act="open" data-p="${esc(join(dir, e.name))}"><span class="ch-ico">${I.file}</span><span class="ch-grow"><span class="ch-t ch-code">${esc(e.name)}</span>${e.size != null ? `<span class="ch-sub">${e.size >= 1024 ? (e.size / 1024).toFixed(1) + " KB" : num(e.size) + " bytes"}</span>` : ""}</span><span class="ch-chev">${I.chev}</span></button>`).join("")}</div>` : empty(t("emptyFolder"), t("nothingHere"))}
          <div class="ch-pad ch-sub">${esc(t("noSecretFiles"))}</div>`;
        },
        submit(e) { if (e && e.target && e.target.id === "ch-sf") return runSearch(); },
        async click(a, b) {
          if (ed.click(a)) return;
          if (a === "cd") { dir = b.dataset.p; found = null; fromSearch = false; s.data = null; s.draw(); return s.load(); }
          if (a === "open") { fromSearch = false; return openFile(b.dataset.p); }
          if (a === "hit") { fromSearch = true; return openFile(b.dataset.p, num(b.dataset.l)); }
          if (a === "search-clear") { found = null; qtext = ""; return s.draw(); }
          if (a === "search-again") return runSearch();
          if (a === "close") { file = null; cf = false; s.error = ""; s.status = ""; return s.draw(); }
          if (a === "reload-file") { s.error = ""; s.errStatus = 0; return openFile(file.path); }
          if (a === "revert-edit") { text = file.orig; return s.draw(); }
          if (a === "save") { cf = true; return s.draw(); }
          if (a === "cf-no") { cf = false; return s.draw(); }
          if (a === "save-yes") { const f = file, tx = text; return s.act(async () => { try { const r = await api(project, "PUT", "files/write", { path: f.path, text: tx, base_sha: f.sha }); f.orig = tx; if (r && r.sha) f.sha = r.sha; } finally { cf = false; } }, t("savedPath", { path: f.path })); }
        },
        input(t) {
          if (t.id === "ch-ed") { const was = text !== file.orig; text = t.value; if (was !== (text !== file.orig)) s.draw(); }
          else if (t.id === "ch-sq") qtext = t.value;
        },
      };
    });
  }

  // =============================================================== Terminal (a live shell over a WebSocket, and one command at a time as the fallback)
  // No outside terminal library: a plain output block with scrollback, an input line, Stop and Reconnect. The server hides secrets
  // as they print; this file also masks the usual token shapes and strips the colour and cursor codes a shell sends.
  const SCROLLBACK = 200000;
  function ansiStream() {
    let pend = "", out = "";
    const dec = new TextDecoder();
    const CSI = /\x1b\[[0-?]*[ -\/]*[@-~]/g, OSC = /\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, ESC2 = /\x1b[()#][0-9A-Za-z]|\x1b[=>78MDEHc]/g;
    return {
      get text() { return out; },
      clear() { out = ""; pend = ""; },
      push(buf) {
        let t = pend + (typeof buf === "string" ? buf : dec.decode(buf, { stream: true })); pend = "";
        const i = t.lastIndexOf("\x1b");
        if (i >= 0 && t.length - i < 32 && !/^\x1b(\[[0-?]*[ -\/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|[()#][0-9A-Za-z]|[=>78MDEHc])/.test(t.slice(i))) { pend = t.slice(i); t = t.slice(0, i); }
        t = t.replace(OSC, "").replace(CSI, "").replace(ESC2, "").replace(/\x1b/g, "").replace(/\x07/g, "").replace(/\r\n/g, "\n");
        if (t.endsWith("\r")) { pend = "\r" + pend; t = t.slice(0, -1); }   // a lone return at the end may be the first half of a return and newline
        for (const ch of mask(t)) {
          if (ch === "\r") { const n = out.lastIndexOf("\n"); out = out.slice(0, n + 1); }   // a carriage return starts the line again
          else if (ch === "\b") out = out.slice(0, -1);
          else out += ch;
        }
        if (out.length > SCROLLBACK) { const cut = out.indexOf("\n", out.length - SCROLLBACK); out = out.slice(cut < 0 ? out.length - SCROLLBACK : cut + 1); }
      },
    };
  }
  const ended = (k) => w("end_", k);
  function terminal(box, project, sub) {
    return panel(box, project, sub, (s) => {
      // phase: idle (not started), connecting, live, ended (closed, can reconnect), blocked (no live terminal here)
      let phase = "idle", why = "", ws = null, cf = false, line = "", hist = [], hi = -1, fold = false, timer = 0, raf = 0;
      let cmd = "", out = [];
      const stream = ansiStream();
      const url = () => `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}${base(project)}/terminal/ws`;
      const pre = () => s.root.querySelector("#ch-term");
      const paint = () => {
        raf = 0; const p = pre(); if (!p) return;
        const near = p.scrollHeight - p.scrollTop - p.clientHeight < 40;
        p.textContent = stream.text || "";
        if (near) p.scrollTop = p.scrollHeight;
      };
      const later = () => { if (!raf) raf = requestAnimationFrame(paint); };
      const send = (d) => { if (ws && ws.readyState === 1) ws.send(typeof d === "string" ? new TextEncoder().encode(d) : d); };
      const ctl = (o) => { if (ws && ws.readyState === 1) ws.send(JSON.stringify(o)); }; // text frames are the socket's own words (a resize); keys go as binary
      const size = () => { const p = pre(); if (!p) return { cols: 80, rows: 24 }; const fs = parseFloat(getComputedStyle(p).fontSize) || 13; return { cols: Math.max(20, Math.min(200, Math.floor(p.clientWidth / (fs * 0.6)))), rows: 24 }; };
      const end = (reason, text) => { clearTimeout(timer); if (phase === "ended" || phase === "blocked") return; phase = "ended"; why = text || ended(reason) || t("sessEnded"); cf = false; ws = null; s.draw(); };
      const close = () => { clearTimeout(timer); if (ws) { const w = ws; ws = null; w.onclose = w.onmessage = w.onerror = null; try { w.close(); } catch { /* gone */ } } };
      s.cleanup.push(() => { close(); cancelAnimationFrame(raf); });
      const connect = async () => {
        close(); stream.clear(); phase = "connecting"; why = ""; cf = false; s.error = ""; s.draw();
        try { const l = await api(project, "GET", "terminal/live"); if (l && l.live) { phase = "blocked"; why = t("alreadyOpen"); fold = true; return s.draw(); } }
        catch (err) { phase = "blocked"; why = fail(err); fold = true; return s.draw(); }
        let w;
        try { w = new WebSocket(url()); } catch { phase = "blocked"; why = t("noLive"); fold = true; return s.draw(); }
        ws = w; w.binaryType = "arraybuffer";
        timer = setTimeout(() => { if (phase === "connecting") { close(); phase = "blocked"; why = t("noAnswer"); fold = true; s.draw(); } }, 10000);
        w.onmessage = (ev) => {
          if (typeof ev.data === "string") {
            let m = null; try { m = JSON.parse(ev.data); } catch { /* not for us */ }
            if (!m) return;
            if (m.type === "ready") { clearTimeout(timer); phase = "live"; why = ""; s.draw(); ctl({ type: "resize", ...size() }); const i = s.root.querySelector("#ch-li"); if (i) i.focus({ preventScroll: true }); }
            else if (m.type === "closed") end(m.reason);
            return;
          }
          stream.push(ev.data); later();
        };
        w.onclose = async () => {
          if (ws !== w) return;
          if (phase !== "connecting") return end("gone", t("dropped"));
          clearTimeout(timer); ws = null;
          // A refused upgrade shows a browser nothing, so ask the pre-check again: it runs the same checks and has the server's own sentence.
          let said = "";
          try { const l = await api(project, "GET", "terminal/live"); if (l && l.live) said = t("alreadyOpen"); } catch (err) { said = err && err.message && !/^HTTP \d+/.test(err.message) ? err.message : ""; }
          if (phase !== "connecting" || ws) return;
          phase = "blocked"; why = said || t("noLiveOne"); fold = true; s.draw();
        };
        w.onerror = () => { /* onclose says it */ };
      };
      const stop = () => s.act(async () => { cf = false; try { await api(project, "POST", "terminal/stop", {}); } catch (err) { if (!(err && err.status === 404)) throw err; } setTimeout(() => { if (phase === "live") end("stop"); }, 1500); });
      const pillFor = () => phase === "live" ? pill(t("p_live"), "ok") : phase === "connecting" ? pill(t("p_connecting")) : phase === "ended" ? pill(t("p_ended")) : phase === "blocked" ? pill(t("p_blocked"), "bad") : pill(t("p_idle"));

      const oneCmd = () => {
        const earlier = s.data.items.filter((h) => !out.some((o) => o.cmd === h.cmd && o.at === h.at)).slice(0, 10);
        return `<div class="ch-pad ch-sub">${esc(t("oneCmdNote"))}</div>
          <div class="d-card ch-card"><form class="ch-form" id="ch-tf"><label class="ch-lab in" for="ch-cmd">${esc(t("command"))}</label><div class="ch-cmdrow"><span class="ch-prompt" aria-hidden="true">$</span><input class="mb-input ch-codein" id="ch-cmd" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="git status" value="${esc(cmd)}" /></div>
            <button type="submit" class="mb-btn primary" data-act="run" ${s.busy || !cmd.trim() ? "disabled" : ""}>${esc(s.busy ? t("running") : t("run"))}</button></form></div>
          ${out.map((o) => `<div class="ch-run"><div class="ch-runhead"><span class="ch-code ch-runcmd">$ ${esc(o.cmd)}</span>${o.err ? pill(t("notRun"), "bad") : pill(o.code === 0 ? t("done") : t("exitN", { n: num(o.code) }), o.code === 0 ? "ok" : "bad")}</div>
            ${o.err ? `<div class="ch-pad ch-why">${esc(o.err)}</div>` : `<pre class="ch-pre" tabindex="0" aria-label="${esc(t("outputOf", { cmd: o.cmd }))}">${esc(mask(o.output) || t("noOutput"))}</pre>${o.note ? `<div class="ch-pad ch-sub">${esc(o.note)}</div>` : ""}`}</div>`).join("")}
          ${lab(t("earlierCmds"))}
          ${earlier.length ? `<div class="d-card ch-card">${earlier.map((h) => `<button type="button" class="ch-row ch-pick" data-act="again" data-c="${esc(h.cmd)}"><span class="ch-grow"><span class="ch-t ch-code">${esc(h.cmd)}</span><span class="ch-sub">${(h.at || h.started) ? esc(when(h.at || h.started)) : ""}${(h.exit != null || h.exit_code != null) ? ` · ${(h.exit != null ? h.exit : h.exit_code) === 0 ? t("doneL") : t("exitL", { n: num(h.exit != null ? h.exit : h.exit_code) })}` : ""}</span></span><span class="ch-sub">${esc(t("useAgain"))}</span></button>`).join("")}</div>` : empty(t("noCmds"), t("noCmdsSub"))}`;
      };

      return {
        load: async () => { let items = []; try { items = list(await api(project, "GET", "terminal/history"), "history"); } catch { /* the live terminal can still work */ } return { items }; },
        after() { if (pre()) { pre().textContent = stream.text || ""; pre().scrollTop = pre().scrollHeight; } },
        render() {
          const live = phase === "live", busyConn = phase === "connecting";
          const startLabel = phase === "ended" ? t("reconnect") : t("startTerm");
          return `${msg(s.error)}
          <div class="ch-pad ch-sub">${esc(t("termNote"))}</div>
          <div class="ch-livebar"><span class="ch-grow"><span class="ch-t">${esc(t("liveTerm"))}</span><span class="ch-sub">${why ? esc(why) : esc(live ? t("typeBelow") : busyConn ? t("openingShell") : t("p_idle"))}</span></span>${pillFor()}</div>
          ${live || phase === "ended" || busyConn ? `<pre class="ch-term" id="ch-term" tabindex="0" role="log" aria-label="${esc(t("termOut"))}"></pre>` : ""}
          ${live ? `<form class="ch-form ch-linef" id="ch-lf"><label class="ch-lab in" for="ch-li">${esc(t("typeCmd"))}</label><div class="ch-cmdrow"><span class="ch-prompt" aria-hidden="true">$</span><input class="mb-input ch-codein" id="ch-li" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" enterkeyhint="send" value="${esc(line)}" /></div>
            <div class="ch-btns"><button type="submit" class="mb-btn primary">${esc(t("send"))}</button><button type="button" class="mb-btn" data-act="ctrlc">${esc(t("interrupt"))}</button></div></form>` : ""}
          ${cf ? confirmBox({ title: t("stopQ"), body: t("stopBody"), yes: "stop-yes", yesLabel: t("yesStop"), busy: s.busy, danger: true })
            : `<div class="ch-btns">${live ? `<button type="button" class="mb-btn danger" data-act="stop" ${s.busy ? "disabled" : ""}>${esc(t("stop"))}</button>` : `<button type="button" class="mb-btn primary" data-act="start" ${busyConn ? "disabled" : ""}>${esc(busyConn ? t("connectingDots") : startLabel)}</button>`}</div>`}
          ${live ? "" : `<button type="button" class="ch-quiet" data-act="fold" aria-expanded="${fold}"><span class="ch-chev${fold ? " open" : ""}">${I.chev}</span><span>${esc(t("oneInstead"))}</span></button>${fold ? oneCmd() : ""}`}`;
        },
        key(e) {
          if (e.target.id === "ch-li") {
            if (e.key === "ArrowUp" && hist.length) { e.preventDefault(); hi = Math.min(hist.length - 1, hi + 1); line = hist[hist.length - 1 - hi]; e.target.value = line; }
            else if (e.key === "ArrowDown") { e.preventDefault(); hi = Math.max(-1, hi - 1); line = hi < 0 ? "" : hist[hist.length - 1 - hi]; e.target.value = line; }
            else if ((e.ctrlKey || e.metaKey) && (e.key === "c" || e.key === "C") && e.target.selectionStart === e.target.selectionEnd) { e.preventDefault(); send("\x03"); }
            return;
          }
          if (e.target.id === "ch-cmd" && e.key === "ArrowUp" && !cmd && s.data.items[0]) { e.preventDefault(); cmd = s.data.items[0].cmd; s.draw(); }
        },
        input(t) {
          if (t.id === "ch-li") line = t.value;
          else if (t.id === "ch-cmd") { const was = !cmd.trim(); cmd = t.value; if (was !== !cmd.trim()) s.draw(); }
        },
        click(a, b) {
          if (a === "start") return connect();
          if (a === "stop") { cf = true; return s.draw(); }
          if (a === "cf-no") { cf = false; return s.draw(); }
          if (a === "stop-yes") return stop();
          if (a === "ctrlc") { send("\x03"); const i = s.root.querySelector("#ch-li"); if (i) i.focus({ preventScroll: true }); return; }
          if (a === "fold") { fold = !fold; return s.draw(); }
          if (a === "again") { cmd = b.dataset.c; s.draw(); const i = s.root.querySelector("#ch-cmd"); if (i) i.focus(); return; }
        },
        async submit(e) {
          if (e && e.target && e.target.id === "ch-lf") {
            const t = line; if (phase !== "live") return;
            send(t + "\r"); if (t.trim() && hist[hist.length - 1] !== t) hist.push(t); hist = hist.slice(-50); hi = -1; line = "";
            const i = s.root.querySelector("#ch-li"); if (i) { i.value = ""; i.focus({ preventScroll: true }); }
            return;
          }
          const c = cmd.trim(); if (!c || s.busy) return;
          s.busy = true; s.error = ""; s.draw();
          try { const r = await api(project, "POST", "terminal/run", { cmd: c }); out.unshift({ cmd: c, output: r.output != null ? r.output : r.stdout || "", code: r.exit != null ? r.exit : r.exit_code != null ? r.exit_code : 0, note: r.note || "", at: Date.now() }); cmd = ""; try { s.data = await this.load(); } catch { /* history is a bonus */ } }
          catch (err) { out.unshift({ cmd: c, err: fail(err), at: Date.now() }); }
          s.busy = false; s.draw();
          const i = s.root.querySelector("#ch-cmd"); if (i) i.focus({ preventScroll: true });
        },
      };
    });
  }

  // =============================================================== Go back (rollback and preview links)
  function goback(box, project, sub) {
    return panel(box, project, sub, (s) => {
      let cf = null;
      return {
        load: async () => { const d = await api(project, "GET", "deploy"); let pv = []; try { pv = list(await api(project, "GET", "previews"), "previews"); } catch { /* optional */ } return { hist: list(d, "history"), prev: pv, way: d && d.way }; },
        render() {
          const h = s.data.hist, pv = s.data.prev, TARGET = { github: "GitHub", vercel: "Vercel", railway: "Railway", render: "Render" };
          return `${msg(s.error)}${s.status ? `<div class="ch-status" role="status">${esc(s.status)}</div>` : ""}
          <div class="ch-pad ch-sub">${esc(t("pickEarlier"))}</div>
          ${h.length ? `<div class="d-card ch-card">${h.map((r, i) => {
            const what = typeof r.what === "string" ? r.what.replace(/\s+/g, " ").trim() : "", cut = what.length > 60 ? what.slice(0, 59).trimEnd() + "…" : what;
            const mins = (x) => Math.floor((+x || 0) / 60000), twin = h.filter((o) => mins(o.created) === mins(r.created)).length > 1, w = twin ? whenSec(r.created) : when(r.created);
            const nm = (TARGET[r.target] || r.target) ? t("vNamed", { target: TARGET[r.target] || r.target, when: w || t("anEarlier") }) : t("vPlain", { when: w || t("anEarlier") });
            const blocked = r.can_rollback === false || i === 0 && r.can_rollback == null && h.length === 1;
            const why = r.can_rollback === false ? (r.rollback_reason || t("noGoBack")) : "";
            return `<div class="ch-item"><div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(cut || nm)}</span><span class="ch-sub">${esc(cut ? nm : TARGET[r.target] || r.target || "")} · ${esc(r.status || "")}${i === 0 ? esc(t("newest")) : ""}</span></span>${r.url && /^https:\/\//.test(r.url) ? `<a class="ch-ext" href="${esc(r.url)}" target="_blank" rel="noopener noreferrer" aria-label="${esc(t("openIn", { name: nm }))}">${I.ext}</a>` : ""}</div>
              ${cf === r.id ? confirmBox({ title: t("goQ", { nm }), body: r.target === "github" || !r.target ? t(s.data.way === "copy" ? "goGh" : "goGhMain") : t("goOther", { to: TARGET[r.target] || r.target }), yes: "go-yes", yesLabel: t("yesGo"), busy: s.busy, danger: true })
              : `<div class="ch-btns ch-padb"><button type="button" class="mb-btn sm" data-act="go" data-id="${esc(r.id)}" ${blocked || why ? "disabled" : ""} ${why ? `aria-describedby="ch-why-${esc(r.id)}"` : ""}>${esc(t("goThis"))}</button></div>${why ? `<div class="ch-pad ch-why" id="ch-why-${esc(r.id)}">${esc(why)}</div>` : ""}`}</div>`;
          }).join("")}</div>` : empty(t("nothingSent"), t("nothingSentSub"))}
          ${lab(t("pvLinks"))}
          ${pv.length ? `<div class="d-card ch-card">${pv.map((p) => `<div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(p.label || p.url)}</span><span class="ch-sub">${esc(when(p.created))}</span></span>${p.url && /^(https:\/\/|\/api\/)/.test(p.url) ? `<a class="ch-ext" href="${esc(p.url)}" target="_blank" rel="noopener noreferrer" aria-label="${esc(t("openIn", { name: p.label || p.url }))}">${I.ext}</a>` : ""}</div>`).join("")}</div>` : empty(t("noPvLinks"), t("noPvLinksSub"))}`;
        },
        click(a, b) {
          if (a === "go") { cf = b.dataset.id; return s.draw(); }
          if (a === "cf-no") { cf = null; return s.draw(); }
          if (a === "go-yes") { const id = cf; let main = false; return s.act(async () => { let r; try { r = await api(project, "POST", "deploy/rollback", { history_id: id }); } finally { cf = null; } s.data = await this.load(); main = !!(r && (r.landed || r.way === "main")); }, "").then(() => { if (!s.error) { s.status = t(main ? "goneMain" : "goneDone"); s.draw(); } }); }
        },
      };
    });
  }

  // =============================================================== Runs and cost
  function runs(box, project, sub) {
    return panel(box, project, sub, (s) => ({
      load: async () => ({ items: list(await api(project, "GET", "runs/usage"), "runs") }),
      render() {
        // A Builder's file change is a line with no cost: it is listed apart, so the totals stay the runs'.
        const changes = s.data.items.filter((r) => r.kind === "change"), it = s.data.items.filter((r) => r.kind !== "change");
        const total = it.reduce((a, r) => a + num(r.cost), 0), toks = it.reduce((a, r) => a + num(r.tokens), 0);
        const chg = changes.length ? `${lab(t("botChanges"))}<div class="d-card ch-card">${changes.map((r) => `<div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(botName(r.bot))} ${esc(r.what || t("changedFile"))}</span><span class="ch-sub">${esc(when(r.started))}${r.branch ? esc(t("workCopyB", { b: r.branch })) : ""}</span></span></div>`).join("")}</div>` : "";
        const dur = (r) => { const a = new Date(r.started), b = new Date(r.finished); if (isNaN(a) || isNaN(b) || !r.finished) return r.finished ? "" : t("stillRunning"); const m = Math.max(0, Math.round((b - a) / 60000)); return m < 1 ? t("underMin") : t("minN", { m }); };
        return `${it.length ? `<div class="d-card ch-card"><div class="ch-row"><span class="ch-grow"><span class="ch-sub">${esc(it.length === 1 ? t("run1") : t("runN", { n: it.length }))}</span><span class="ch-big">${money(total)}</span></span><span class="ch-sub">${esc(t("tokens", { n: toks.toLocaleString() }))}</span></div></div>
          ${lab(t("eachRun"))}<div class="d-card ch-card">${it.map((r) => `<div class="ch-row"><span class="ch-grow"><span class="ch-t">${esc(botName(r.bot))}</span><span class="ch-sub">${esc(when(r.started))}${dur(r) ? ` · ${esc(dur(r))}` : ""} · ${esc(t("tokens", { n: num(r.tokens).toLocaleString() }))}</span></span><span class="ch-fig">${money(r.cost)}</span></div>`).join("")}</div>` : empty(t("noRuns"), t("noRunsSub"))}${chg}`;
      },
    }));
  }

  const MAKERS = { prs, branches, history, checks, logs, files, terminal, goback, runs };

  // =============================================================== the group behind one tab, and the switch
  const HS = {};      // per project: which pill is chosen
  const key = (p) => `vb-vx-hood-${p.id}`;
  const isOn = (p) => !!p && store.get(key(p)) === "on";

  // The tab list in the shape the contract names: [{id, label, draw(el)}]. Four now: Files, Terminal, History, Activity.
  function tabs(project) {
    return subs().map((x) => ({ id: x.id, label: x.label, draw: (el) => (GROUPS[x.id] ? segPanel(el, project, x.id) : MAKERS[x.id](el, project, PANEL(x.id))) }));
  }
  // History and Activity hold several of the old panels behind a small segmented control (.mb-seg). Versions shows Working copies, then Go back below it.
  const SEG = {};     // per project and section: which segment is chosen
  function segPanel(box, project, gid) {
    const segs = GROUPS[gid], sk = gid + ":" + project.id;
    let cur = segs.some(([id]) => id === SEG[sk]) ? SEG[sk] : segs[0][0], live = null;
    box.replaceChildren();
    const wrap = document.createElement("div");
    wrap.className = "ch-seggroup";
    wrap.innerHTML = `<div class="ch-segbar"><div class="mb-seg ch-segs" role="tablist" aria-label="${esc(t(`m_${gid}`))}">${segs.map(([id, k]) => `<button type="button" role="tab" id="ch-sg-${id}" data-seg="${id}" aria-selected="false" tabindex="-1">${esc(t(k))}</button>`).join("")}</div></div><div class="ch-segpane" role="tabpanel"></div>`;
    box.appendChild(wrap);
    const pane = wrap.querySelector(".ch-segpane");
    const stop = () => { if (live) live.forEach((x) => x && x.stop && x.stop()); live = null; };
    const show = (id) => {
      cur = id; SEG[sk] = id; stop();
      wrap.querySelectorAll("[data-seg]").forEach((b) => { const on = b.dataset.seg === id; b.classList.toggle("on", on); b.setAttribute("aria-selected", on); b.tabIndex = on ? 0 : -1; if (on) pane.setAttribute("aria-labelledby", b.id); });
      pane.replaceChildren();
      if (id === "branches") {   // Versions: the working copies, and under them the list to go back to
        const a = document.createElement("div"), b = document.createElement("div"); pane.append(a, b);
        live = [MAKERS.branches(a, project, PANEL("branches")), MAKERS.goback(b, project, PANEL("goback"))];
      } else live = [MAKERS[id](pane, project, PANEL(id))];
    };
    wrap.querySelector(".ch-segs").addEventListener("click", (e) => { const b = e.target.closest("[data-seg]"); if (b && b.dataset.seg !== cur) show(b.dataset.seg); });
    wrap.querySelector(".ch-segs").addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      const i = segs.findIndex(([id]) => id === cur), n = segs[(i + (e.key === "ArrowRight" ? 1 : segs.length - 1)) % segs.length][0];
      e.preventDefault(); show(n); wrap.querySelector(`#ch-sg-${n}`).focus();
    });
    show(cur);
    return { stop };
  }
  // The one "Under the hood" tab: one dropdown (icon and word for each of four sections), then the chosen section.
  const MI = {
    files: ic('<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>'),
    terminal: ic('<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M7 10l3 2-3 2M12.5 15H17"/>'),
    history: ic('<path d="M3 12a9 9 0 1 0 3-6.7M3 4v5h5"/><path d="M12 8v4l3 2"/>'),
    activity: ic('<path d="M3 12h4l3-8 4 16 3-8h4"/>'),
  };
  function group(el, project) {
    const all = tabs(project);
    let cur = HS[project.id] && all.some((t) => t.id === HS[project.id]) ? HS[project.id] : all[0].id, live = null;
    el.replaceChildren();
    const root = document.createElement("div");
    root.className = "ch";
    const chev = '<svg class="i ch-ddc" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>';
    root.innerHTML = `<div class="ch-ddwrap"><button type="button" class="ch-dd" id="ch-dd" aria-haspopup="listbox" aria-expanded="false" aria-label="${esc(t("underHood"))}"><span class="ch-ddl"></span>${chev}</button><div class="ch-ddm" role="listbox" aria-label="${esc(t("underHood"))}" hidden>${all.map((t) => `<button type="button" class="ch-pl" role="option" id="ch-pl-${t.id}" data-id="${t.id}" aria-selected="false" tabindex="-1">${MI[t.id]}<span>${esc(t.label)}</span></button>`).join("")}</div></div><div class="ch-pane" id="ch-pane" role="tabpanel"></div>`;
    el.appendChild(root);
    const pane = root.querySelector("#ch-pane"), dd = root.querySelector(".ch-dd"), menu = root.querySelector(".ch-ddm"), ddl = root.querySelector(".ch-ddl");
    const closeMenu = (back) => { menu.hidden = true; dd.setAttribute("aria-expanded", "false"); document.removeEventListener("pointerdown", outside, true); if (back) dd.focus(); };
    const outside = (e) => { if (!root.querySelector(".ch-ddwrap").contains(e.target)) closeMenu(); };
    const openMenu = () => { menu.hidden = false; dd.setAttribute("aria-expanded", "true"); document.addEventListener("pointerdown", outside, true); (menu.querySelector('[aria-selected="true"]') || menu.firstElementChild).focus(); };
    const show = (id) => {
      cur = id; HS[project.id] = id;
      root.querySelectorAll(".ch-pl").forEach((b) => { const on = b.dataset.id === id; b.setAttribute("aria-selected", on); b.tabIndex = on ? 0 : -1; if (on) { pane.setAttribute("aria-labelledby", b.id); ddl.innerHTML = b.innerHTML; } });
      if (live && live.stop) live.stop();
      live = all.find((t) => t.id === id).draw(pane);
    };
    dd.addEventListener("click", () => (menu.hidden ? openMenu() : closeMenu(true)));
    menu.addEventListener("click", (e) => { const b = e.target.closest(".ch-pl"); if (b) { closeMenu(true); show(b.dataset.id); } });
    menu.addEventListener("keydown", (e) => {
      if (e.key === "Escape") { e.preventDefault(); closeMenu(true); return; }
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault(); const items = [...menu.children], i = items.indexOf(document.activeElement); items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length].focus();
    });
    show(cur);
  }

  // "Show details": one switch in the project header, remembered for this project on this device.
  function sw(el, project, onChange) {
    if (!el) return;
    const draw = () => { const on = isOn(project); el.innerHTML = `<button type="button" class="ch-detsw" role="switch" aria-checked="${on}" aria-label="${esc(t("showDetails"))}"><span class="ch-detlab">${esc(t("showDetails"))}</span><span class="ch-sw" aria-hidden="true"><i></i></span></button>`; };
    draw();
    el.onclick = (e) => {
      if (!e.target.closest(".ch-detsw")) return;
      store.set(key(project), isOn(project) ? "off" : "on"); draw();
      if (typeof onChange === "function") onChange(isOn(project));
    };
  }

  window.MB = window.MB || {};
  // For the Deploy tab's next step: turn "Show details" on, and make the next Under the hood screen the proposals,
  // with the form (or the proposal) for the branch that was just sent.
  const setOn = (p, on) => { if (p) store.set(key(p), on ? "on" : "off"); };
  // Any code that jumps to a place by the old name of a panel (prs, branches, history, checks, logs, files, terminal, goback, runs) lands on its section and segment.
  const SPOT = { files: ["files"], terminal: ["terminal"], prs: ["history", "prs"], history: ["history", "history"], branches: ["history", "branches"], goback: ["history", "branches"], checks: ["history", "checks"], logs: ["activity", "logs"], runs: ["activity", "runs"] };
  const go = (p, name) => { const w = SPOT[name] || (SUB_IDS.includes(name) ? [name] : null); if (!p || !w) return false; HS[p.id] = w[0]; if (w[1]) SEG[w[0] + ":" + p.id] = w[1]; return true; };
  const openProposal = (p, branch) => { if (!p) return; go(p, "prs"); if (branch) NEXT[p.id] = String(branch).slice(0, 200); };
  MB.codeHood = { switch: sw, tabs, panel: group, on: isOn, setOn, openProposal, go };
})();
