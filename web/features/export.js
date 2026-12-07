// Export anything a Bot made, and leave with everything (spec 2.4). Server side: server/src/features/export.rs.
// - MB.exportMenu(button, artifactId, version): the Export menu of a Library file or a board.
// - Settings > You > "Your data": everything in one file, and Bot templates in and out.
(() => {
  const T = {
    en: {
      googleHint: "Saved. Add it to Google Drive and it opens in {app}.", export: "Download", exportAs: "Download as", original: "The file as made", failed: "Couldn't make that file. The original is still there.", working: "Making the file…",
      outside: "This page loads parts from the internet, so the copy may look different.", noTool: "{n} more formats need a tool this server does not have yet.", title: "Your data", sum: "Everything in one file",
      all: "Download everything", allHelp: "Vault exports separately.",
      memoryText: "Memory as text", memoryJson: "Memory for backup",
      tplTitle: "Bot templates", tplHelp: "One small file per Bot. No memory, keys or chats.",
      tplImport: "Import a Bot template", tplShow: "Add this Bot?", tplNot: "Not checked by VectoBots. Read it first. It will use this server's usual AI, not the one in the file. You can change that in its settings.",
      tplAdd: "Add Bot", fName: "Name", fDoes: "What it does", fDoesnt: "What it does not do", fRules: "Rules", fSoul: "Its instructions", fOwns: "What it owns", fReports: "Who it reports to", fTitle: "Title", showFile: "Show the file", cancel: "Cancel", tplBad: "That is not a Bot template.", tplDone: "{name} was added.", tplOne: "Share as a template file",
      words: "export download backup data template import bot memory json markdown pdf word excel docx xlsx leave",
    },
    es: {
      googleHint: "Guardado. Agrégalo a Google Drive y se abre en {app}.", export: "Descargar", exportAs: "Descargar como", original: "El archivo tal como se hizo", failed: "No se pudo hacer ese archivo. El original sigue ahí.", working: "Preparando el archivo…",
      outside: "Esta página carga partes desde internet, así que la copia puede verse distinta.", noTool: "{n} formatos más necesitan una herramienta que este servidor aún no tiene.", title: "Tus datos", sum: "Todo en un archivo",
      all: "Descargar todo", allHelp: "La Bóveda se exporta aparte.",
      memoryText: "Memoria como texto", memoryJson: "Memoria para respaldo",
      tplTitle: "Plantillas de Bots", tplHelp: "Un archivo pequeño por Bot. Sin memoria, claves ni chats.",
      tplImport: "Importar una plantilla de Bot", tplShow: "¿Agregar este Bot?", tplNot: "No revisada por VectoBots. Léela antes. Usará la IA habitual de este servidor, no la del archivo. Puedes cambiarla en sus ajustes.",
      tplAdd: "Agregar Bot", fName: "Nombre", fDoes: "Qué hace", fDoesnt: "Qué no hace", fRules: "Reglas", fSoul: "Sus instrucciones", fOwns: "De qué se encarga", fReports: "A quién reporta", fTitle: "Título", showFile: "Mostrar el archivo", cancel: "Cancelar", tplBad: "Eso no es una plantilla de Bot.", tplDone: "Se agregó {name}.", tplOne: "Compartir como archivo de plantilla",
      words: "exportar descargar respaldo datos plantilla importar bot memoria json markdown pdf word excel docx xlsx salir",
    },
  };
  const lang = () => { let l = ""; try { l = MB.lang || document.documentElement.lang || navigator.language || "en"; } catch { /* en */ } return String(l).toLowerCase().startsWith("es") ? "es" : "en"; };
  const t = (k, v) => { const s = T[lang()][k] ?? T.en[k] ?? k; return v ? s.replace(/\{(\w+)\}/g, (m, x) => v[x] ?? m) : s; };
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  // app.js and controls.js load before this file, so this normally runs at once (a page opened straight on Settings finds the section).
  const ok = () => typeof MB !== "undefined" && MB.menu && MB.api && MB.settingsTab;
  const ready = (f) => { if (ok()) return f(); const w = setInterval(() => { if (ok()) { clearInterval(w); f(); } }, 100); };

  // The file comes by an ordinary link so the browser saves it; the server answers a failed conversion with words.
  async function take(url, fallbackName) {
    MB.toast?.(t("working"));
    try {
      const r = await fetch(url, { credentials: "same-origin" });
      if (!r.ok) { let m = ""; try { m = (await r.json()).error || ""; } catch { /* no body */ } throw new Error(m || t("failed")); }
      const cd = r.headers.get("content-disposition") || "", name = /filename="([^"]+)"/.exec(cd)?.[1] || fallbackName;
      const a = document.createElement("a"), href = URL.createObjectURL(new Blob([await r.arrayBuffer()], { type: "application/octet-stream" }));
      a.href = href; a.download = name; document.body.append(a); a.click(); a.remove();
      setTimeout(() => URL.revokeObjectURL(href), 10000);
      return true;
    } catch (err) { MB.toast?.(err.message || t("failed"), { kind: "error" }); return false; }
  }

  // opts.doc: a Doc. Word (.docx) and PDF come first, in plain words; the rest follow.
  MB.exportMenu = async (button, id, v, opts) => {
    let j;
    try { j = await MB.api("GET", `/api/artifacts/${id}/v/${v}/exports`); } catch { MB.toast?.(t("failed"), { kind: "error" }); return; }
    let opts2 = j.options || [];
    if (opts?.doc) { // a Doc: five plain rows in this order
      const DOC = { docx: ["Word (.docx)", "Word (.docx)"], pdf: ["PDF", "PDF"], epub: ["EPUB", "EPUB"], txt: ["Plain text (.txt)", "Texto (.txt)"], original: ["Markdown (.md)", "Markdown (.md)"] }, order = Object.keys(DOC);
      opts2 = order.map((k) => opts2.find((o) => o.id === k)).filter(Boolean).map((o) => ({ ...o, label: DOC[o.id][lang() === "es" ? 1 : 0] }));
    }
    const items = opts2.map((o) => ({ label: opts?.doc ? o.label : o.id === "original" ? t("original") : o.label, icon: "down", onClick: () => take(`/api/artifacts/${id}/v/${v}/export?format=${encodeURIComponent(o.id)}`, `export.${o.ext}`).then((ok) => { if (ok && /^g(sheets|slides)$/.test(o.id)) MB.toast?.(t("googleHint", { app: o.label })); }) }));
    if ((j.options || []).some((o) => o.outside)) items.push("-", { label: t("outside"), info: true });
    const gone = (j.missing || []).filter((m) => !opts?.doc || ["docx", "pdf", "epub", "txt"].includes(m.id));
    if (gone.length) items.push("-", { label: t("noTool", { n: gone.length }), info: true });
    MB.menu(button, items, opts?.doc ? { label: t("export"), title: t("export") } : { label: t("exportAs"), title: t("exportAs") });
  };
  // The one Download menu of a Doc (Word, PDF, EPUB, Text, Markdown). Other kinds (sheets, slides) can pass their own list later.
  MB.docDownload = (button, id, v) => MB.exportMenu(button, id, v, { doc: true });
  MB.exportBotTemplate = (botId) => take(`/api/bots/${botId}/template`, "bot.vectobots-bot.json");
  MB.exportLabel = () => t("export");
  MB.exportTemplateLabel = () => t("tplOne");

  function importTemplate(el) {
    const pick = document.createElement("input");
    pick.type = "file"; pick.accept = ".json,application/json";
    pick.addEventListener("change", async () => {
      const f = pick.files?.[0]; if (!f) return;
      let text = "", j;
      try { text = await f.text(); j = JSON.parse(text); } catch { MB.toast?.(t("tplBad"), { kind: "error" }); return; }
      if (j?.format !== "vectobots-bot") { MB.toast?.(t("tplBad"), { kind: "error" }); return; }
      // The full file is shown before anything is made. Nothing is created without the tap.
      const p = j.profile || {};
      const rows = [["fName", j.name], ["fTitle", p.title], ["fOwns", p.owns], ["fReports", p.reports_to], ["fDoes", p.does], ["fDoesnt", p.doesnt], ["fRules", p.hard_rules], ["fSoul", j.soul]].filter((r) => r[1]);
      const dlg = MB.dialog({ title: t("tplShow"), body: `<p class="mb-sub">${esc(t("tplNot"))}</p><dl class="ex-fields">${rows.map(([k, v]) => `<div><dt>${esc(t(k))}</dt><dd>${esc(v)}</dd></div>`).join("")}</dl>
          <details class="ex-raw"><summary>${esc(t("showFile"))}</summary><pre>${esc(JSON.stringify(j, null, 2))}</pre></details>`,
        actions: [{ label: t("cancel") }, { label: t("tplAdd"), kind: "primary", onClick: async () => {
          try { const b = await MB.api("POST", "/api/bots/import", { template: j }); MB.toast?.(t("tplDone", { name: b.name })); } catch (err) { MB.toast?.(err.message || t("failed"), { kind: "error" }); }
        } }] });
      // The warning is the first thing read: the dialog opens at its top, not at the buttons.
      if (dlg) { dlg.scrollTop = 0; dlg.querySelectorAll(".k-dbody").forEach((x) => { x.scrollTop = 0; }); }
    });
    pick.click();
  }

  ready(() => {
    MB.settingsTab({
      id: "export", title: t("title"), order: 90, page: "you", words: t("words") + " " + T.en.words + " " + T.es.words,
      async summary() { return t("sum"); },
      async render(el) {
        el.innerHTML = `<div class="d-card ex-card"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("all"))}</div><div class="mb-sub">${esc(t("allHelp"))}</div>${MB.learn("export-your-data")}</div></div>
          <div class="s-acts ex-acts"><button type="button" class="mb-btn primary" data-ex-all>${esc(t("all"))}</button>
          <button type="button" class="mb-btn" data-ex-mem="md">${esc(t("memoryText"))}</button><button type="button" class="mb-btn" data-ex-mem="json">${esc(t("memoryJson"))}</button></div></div>
          <div class="d-card ex-card"><div class="mb-row srow"><div class="grow"><div class="s-t">${esc(t("tplTitle"))}</div>${MB.learn("bot-templates")}</div></div>
          <div class="s-acts ex-acts"><button type="button" class="mb-btn" data-ex-import>${esc(t("tplImport"))}</button></div></div>`;
        // A plain link: the browser streams the zip to disk instead of holding it in memory.
        el.querySelector("[data-ex-all]").addEventListener("click", () => { const a = document.createElement("a"); a.href = "/api/export/all"; a.download = "vectobots-everything.zip"; document.body.append(a); a.click(); a.remove(); });
        for (const b of el.querySelectorAll("[data-ex-mem]")) b.addEventListener("click", () => take(`/api/memories/export?format=${b.dataset.exMem}`, `memory.${b.dataset.exMem}`));
        el.querySelector("[data-ex-import]").addEventListener("click", () => importTemplate(el));
      },
    });
  });
})();
