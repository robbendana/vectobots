/* Client CRM: contacts, companies, deal stages, notes and the next follow-up date.
   Data is kept in this browser (localStorage). Export and import with CSV. */
(function () {
  "use strict";
  var C = Core, esc = C.esc, q = C.q;
  C.setDict({
    "Client CRM": "CRM de clientes",
    "Contacts, companies and what to do next. Your data stays in this browser.": "Contactos, empresas y qué sigue. Tus datos se quedan en este navegador.",
    "This is a simple starter, not a finished product. It keeps your data in this browser only. A shared version with sign-in and a database is a later step you can ask your Builder Bot to propose.": "Esto es un punto de partida sencillo, no un producto terminado. Guarda tus datos solo en este navegador. Una versión compartida, con inicio de sesión y base de datos, es un paso posterior que puedes pedirle a tu Bot Builder.",
    "Settings": "Ajustes", "Currency": "Moneda", "Amounts are not converted when you change the currency.": "Los montos no se convierten al cambiar la moneda.",
    "Contacts": "Contactos", "Companies": "Empresas", "Pipeline": "Embudo", "Add contact": "Agregar contacto", "Edit contact": "Editar contacto",
    "Name": "Nombre", "Company": "Empresa", "Email": "Correo", "Phone": "Teléfono", "Stage": "Etapa", "Deal value": "Valor del trato", "Next follow-up": "Próximo seguimiento", "Notes": "Notas",
    "Save": "Guardar", "Cancel": "Cancelar", "Edit": "Editar", "Delete": "Eliminar", "Tap again to delete": "Toca otra vez para eliminar",
    "Lead": "Prospecto", "Talking": "En conversación", "Proposal sent": "Propuesta enviada", "Won": "Ganado", "Lost": "Perdido", "All stages": "Todas las etapas",
    "Search": "Buscar", "Due now": "Para hoy o vencidos", "Sample": "Ejemplo", "Today": "Hoy", "Overdue": "Vencido", "No follow-up": "Sin seguimiento",
    "No contacts yet. Add the first one.": "Aún no hay contactos. Agrega el primero.", "No contact matches.": "Ningún contacto coincide.",
    "Contacts: {0}": "Contactos: {0}", "Open deals": "Tratos abiertos", "Won deals": "Tratos ganados", "Companies: {0}": "Empresas: {0}",
    "Open value": "Valor abierto", "Won value": "Valor ganado", "No company": "Sin empresa", "Name is required.": "El nombre es obligatorio.",
    "The date must look like 2026-03-31.": "La fecha debe verse así: 2026-03-31.", "The value must be a number.": "El valor debe ser un número.", "Saved.": "Guardado.", "Deleted.": "Eliminado.",
    "This is sample data so you can see how it works. It is not real.": "Estos son datos de ejemplo para que veas cómo funciona. No son reales.", "Clear the sample data": "Borrar los datos de ejemplo",
    "Which currency do you use?": "¿Qué moneda usas?", "Pick one. You can change it later in Settings. Amounts are not converted.": "Elige una. Puedes cambiarla después en Ajustes. Los montos no se convierten.", "Use this currency": "Usar esta moneda",
    "Export and import (CSV)": "Exportar e importar (CSV)", "A CSV file opens in Excel, Numbers and Google Sheets. Importing adds to what you have. Nothing is replaced.": "Un archivo CSV se abre en Excel, Numbers y Google Sheets. Al importar se agrega a lo que ya tienes. No se reemplaza nada.",
    "Download CSV": "Descargar CSV", "Show CSV text": "Mostrar texto CSV", "Import a file": "Importar un archivo", "CSV text": "Texto CSV", "Paste CSV text here": "Pega aquí el texto CSV", "Import pasted text": "Importar el texto pegado",
    "No rows found. The first line must name the columns.": "No se encontraron filas. La primera línea debe nombrar las columnas.", "Added {0}.": "Se agregaron {0}.", "Nothing could be added. Check the column names.": "No se pudo agregar nada. Revisa los nombres de las columnas.",
    "Your browser would not save a file here. The text is below. Copy it.": "Tu navegador no guardó un archivo aquí. El texto está abajo. Cópialo.", "File saved.": "Archivo guardado.", "That file is too big (2 MB at most).": "Ese archivo es muy grande (máximo 2 MB).", "The file could not be read.": "No se pudo leer el archivo.",
    "Your browser is full and could not keep this. Download the CSV now so you do not lose it.": "Tu navegador está lleno y no pudo guardar esto. Descarga ya el CSV para no perderlo.",
    "This page cannot keep your changes after you reload it. On its own address, your browser keeps them.": "Esta página no puede conservar tus cambios al recargarla. En su propia dirección, tu navegador sí los conserva."
  });
  var t = C.t;
  var STAGES = ["lead", "talking", "proposal", "won", "lost"];
  function stageName(s) { return { lead: t("Lead"), talking: t("Talking"), proposal: t("Proposal sent"), won: t("Won"), lost: t("Lost") }[s] || s; }
  var COLS = [{ k: "name" }, { k: "company" }, { k: "email" }, { k: "phone" }, { k: "stage" }, { k: "value", num: true }, { k: "next_followup" }, { k: "notes" }];

  var store = C.store("crm");
  var S = store.load({ cur: "", rows: [], seeded: false });
  if (!Array.isArray(S.rows)) S.rows = [];
  var ui = { tab: "contacts", stage: "", find: "", due: false, edit: null, del: null };

  function seed() {
    var d = C.today(), a = C.addDays;
    function r(name, company, stage, value, next, notes) { return { id: C.id(), name: name, company: company, email: name.split(" ")[0].toLowerCase() + "@example.com", phone: "", stage: stage, value: value, next: next, notes: notes, sample: true }; }
    S.rows = [
      r("Ana Torres", "Ejemplo Studio", "talking", 12000, a(d, -2), "Wants a call about the spring program."),
      r("Marcos Díaz", "Ejemplo Studio", "lead", 0, a(d, 0), "Met at an event."),
      r("Lucía Pérez", "Muestra & Co", "proposal", 30000, a(d, 5), "Proposal sent. Waiting for her answer."),
      r("Jorge Ramos", "Muestra & Co", "won", 18000, "", "Signed. Kickoff done."),
      r("Sofía León", "", "lost", 5000, "", "Chose another option.")
    ];
    S.seeded = true;
  }
  if (!S.seeded) { seed(); store.save(S); }
  function save() { var ok = store.save(S); C.keepsNote(q("#keeps"), store); C.afterSave(store, ok); }

  function clean(f) {
    var next = f.next.trim() ? C.toDate(f.next) : "";
    if (!f.name.trim()) return { err: t("Name is required.") };
    if (f.next.trim() && !next) return { err: t("The date must look like 2026-03-31.") };
    var v = f.value.trim() ? C.num(f.value) : 0;
    if (isNaN(v)) return { err: t("The value must be a number.") };
    return { row: { name: f.name.trim().slice(0, 120), company: f.company.trim().slice(0, 120), email: f.email.trim().slice(0, 160), phone: f.phone.trim().slice(0, 40), stage: STAGES.indexOf(f.stage) > -1 ? f.stage : "lead", value: v, next: next, notes: f.notes.trim().slice(0, 2000) } };
  }

  function form() {
    var e = ui.edit, r = e && e !== "new" ? S.rows.filter(function (x) { return x.id === e; })[0] : {};
    r = r || {};
    var L = function (k, label, val, type, extra) { return '<label class="f"><span>' + esc(label) + '</span><input name="' + k + '" type="' + (type || "text") + '" value="' + esc(val == null ? "" : val) + '" ' + (extra || "") + "></label>"; };
    return '<form class="card" id="f" novalidate><h2>' + esc(e === "new" ? t("Add contact") : t("Edit contact")) + '</h2><div class="grid">' +
      L("name", t("Name"), r.name, "text", 'maxlength="120" required autocomplete="off"') + L("company", t("Company"), r.company, "text", 'maxlength="120" list="cos" autocomplete="off"') +
      L("email", t("Email"), r.email, "email", 'maxlength="160"') + L("phone", t("Phone"), r.phone, "tel", 'maxlength="40"') +
      '<label class="f"><span>' + esc(t("Stage")) + '</span><select name="stage">' + STAGES.map(function (s) { return '<option value="' + s + '"' + ((r.stage || "lead") === s ? " selected" : "") + ">" + esc(stageName(s)) + "</option>"; }).join("") + "</select></label>" +
      L("value", t("Deal value"), r.value || "", "text", 'inputmode="decimal"') + L("next", t("Next follow-up"), r.next, "date") +
      '<label class="f wide"><span>' + esc(t("Notes")) + '</span><textarea name="notes" rows="3" maxlength="2000">' + esc(r.notes || "") + "</textarea></label></div>" +
      '<datalist id="cos">' + companies().map(function (c) { return '<option value="' + esc(c.name) + '">'; }).join("") + "</datalist>" +
      '<p class="status bad" id="ferr" role="alert"></p><div class="row"><button type="submit" class="primary">' + esc(t("Save")) + '</button><button type="button" data-a="cancel">' + esc(t("Cancel")) + "</button></div></form>";
  }

  function companies() {
    var m = {};
    S.rows.forEach(function (r) {
      var k = (r.company || "").trim().toLowerCase();
      var c = m[k] || (m[k] = { name: r.company || "", n: 0, open: 0, won: 0 });
      c.n++;
      if (r.stage === "won") c.won += r.value || 0; else if (r.stage !== "lost") c.open += r.value || 0;
    });
    return Object.keys(m).map(function (k) { return m[k]; }).sort(function (a, b) { return a.name.localeCompare(b.name); });
  }

  function dueChip(r) {
    if (!r.next) return '<span class="muted">' + esc(t("No follow-up")) + "</span>";
    var d = C.days(C.today(), r.next);
    var late = d < 0 && r.stage !== "won" && r.stage !== "lost";
    return '<span class="chip' + (d <= 0 && r.stage !== "won" && r.stage !== "lost" ? " need" : "") + '">' + esc(C.dateText(r.next)) + (late ? " · " + esc(t("Overdue")) : d === 0 ? " · " + esc(t("Today")) : "") + "</span>";
  }

  function contacts() {
    var f = ui.find.toLowerCase(), today = C.today();
    var rows = S.rows.filter(function (r) {
      if (ui.stage && r.stage !== ui.stage) return false;
      if (ui.due && !(r.next && r.next <= today && r.stage !== "won" && r.stage !== "lost")) return false;
      return !f || [r.name, r.company, r.email, r.notes].join(" ").toLowerCase().indexOf(f) > -1;
    }).sort(function (a, b) { return (a.next || "9999") < (b.next || "9999") ? -1 : 1; });
    var h = '<div class="row"><button type="button" class="primary" data-a="new">' + esc(t("Add contact")) + '</button>' +
      '<input type="search" id="find" aria-label="' + esc(t("Search")) + '" placeholder="' + esc(t("Search")) + '" value="' + esc(ui.find) + '">' +
      '<select id="stg" aria-label="' + esc(t("Stage")) + '"><option value="">' + esc(t("All stages")) + "</option>" + STAGES.map(function (s) { return '<option value="' + s + '"' + (ui.stage === s ? " selected" : "") + ">" + esc(stageName(s)) + "</option>"; }).join("") + "</select>" +
      '<button type="button" data-a="due" aria-pressed="' + ui.due + '">' + esc(t("Due now")) + "</button></div>";
    if (ui.edit) h += form();
    if (!S.rows.length) return h + '<p class="empty">' + esc(t("No contacts yet. Add the first one.")) + "</p>";
    if (!rows.length) return h + '<p class="empty">' + esc(t("No contact matches.")) + "</p>";
    h += '<table class="tbl"><thead><tr><th>' + esc(t("Name")) + "</th><th>" + esc(t("Stage")) + "</th><th>" + esc(t("Next follow-up")) + '</th><th class="num">' + esc(t("Deal value")) + "</th><th>" + esc(t("Notes")) + "</th><th></th></tr></thead><tbody>";
    rows.forEach(function (r) {
      h += "<tr><td data-l=\"" + esc(t("Name")) + '"><b>' + esc(r.name) + "</b>" + (r.sample ? ' <span class="chip">' + esc(t("Sample")) + "</span>" : "") + (r.company ? '<div class="muted">' + esc(r.company) + "</div>" : "") + (r.email ? '<div class="muted">' + esc(r.email) + "</div>" : "") + "</td>" +
        '<td data-l="' + esc(t("Stage")) + '"><span class="chip">' + esc(stageName(r.stage)) + "</span></td><td data-l=\"" + esc(t("Next follow-up")) + '">' + dueChip(r) + '</td><td class="num" data-l="' + esc(t("Deal value")) + '">' + (r.value ? esc(C.money(r.value, S.cur)) : "") + "</td>" +
        '<td data-l="' + esc(t("Notes")) + '">' + esc(r.notes) + '</td><td><div class="row"><button type="button" data-a="edit" data-id="' + esc(r.id) + '">' + esc(t("Edit")) + '</button><button type="button" class="danger" data-a="del" data-id="' + esc(r.id) + '">' + esc(ui.del === r.id ? t("Tap again to delete") : t("Delete")) + "</button></div></td></tr>";
    });
    return h + "</tbody></table>";
  }

  function companiesView() {
    var list = companies();
    var h = '<p class="muted">' + esc(t("Companies: {0}", list.length)) + '</p><table class="tbl"><thead><tr><th>' + esc(t("Company")) + "</th><th class=\"num\">" + esc(t("Contacts")) + '</th><th class="num">' + esc(t("Open value")) + '</th><th class="num">' + esc(t("Won value")) + "</th></tr></thead><tbody>";
    list.forEach(function (c) {
      h += '<tr><td data-l="' + esc(t("Company")) + '"><b>' + esc(c.name || t("No company")) + '</b></td><td class="num" data-l="' + esc(t("Contacts")) + '">' + c.n + '</td><td class="num" data-l="' + esc(t("Open value")) + '">' + esc(C.money(c.open, S.cur)) + '</td><td class="num" data-l="' + esc(t("Won value")) + '">' + esc(C.money(c.won, S.cur)) + "</td></tr>";
    });
    return h + "</tbody></table>";
  }

  function pipeline() {
    var max = Math.max(1, Math.max.apply(null, STAGES.map(function (s) { return S.rows.filter(function (r) { return r.stage === s; }).length; })));
    return '<div class="cards">' + STAGES.map(function (s) {
      var rs = S.rows.filter(function (r) { return r.stage === s; }), v = rs.reduce(function (a, r) { return a + (r.value || 0); }, 0);
      return '<div class="card"><div class="muted">' + esc(stageName(s)) + '</div><div class="big">' + rs.length + '</div><div class="bar" aria-hidden="true"><i style="width:' + Math.round(rs.length / max * 100) + '%"></i></div><div class="muted">' + esc(C.money(v, S.cur)) + "</div></div>";
    }).join("") + "</div>";
  }

  function draw() {
    q("#tabs").innerHTML = [["contacts", t("Contacts")], ["companies", t("Companies")], ["pipeline", t("Pipeline")]].map(function (x) { return '<button type="button" role="tab" data-a="tab" data-tab="' + x[0] + '" aria-selected="' + (ui.tab === x[0]) + '">' + esc(x[1]) + "</button>"; }).join("");
    var keepFind = document.activeElement && document.activeElement.id === "find";
    q("#view").innerHTML = ui.tab === "contacts" ? contacts() : ui.tab === "companies" ? companiesView() : pipeline();
    if (keepFind) { var f = q("#find"); if (f) { f.focus(); f.setSelectionRange(f.value.length, f.value.length); } }
    C.sampleBar(q("#sample"), S.rows.some(function (r) { return r.sample; }), function () { S.rows = S.rows.filter(function (r) { return !r.sample; }); save(); draw(); });
    var sel = q("#cur"); sel.innerHTML = C.CURRENCIES.map(function (c) { return '<option value="' + c + '"' + (S.cur === c ? " selected" : "") + ">" + c + "</option>"; }).join("");
  }

  document.addEventListener("click", function (e) {
    var b = e.target.closest("[data-a]");
    if (!b || b.closest("#csv")) return;
    var a = b.getAttribute("data-a"), id = b.getAttribute("data-id");
    if (a === "tab") { ui.tab = b.getAttribute("data-tab"); ui.edit = null; }
    else if (a === "new") ui.edit = "new";
    else if (a === "edit") ui.edit = id;
    else if (a === "cancel") ui.edit = null;
    else if (a === "due") ui.due = !ui.due;
    else if (a === "del") {
      if (ui.del !== id) { ui.del = id; } else { S.rows = S.rows.filter(function (r) { return r.id !== id; }); ui.del = null; save(); C.say(t("Deleted.")); }
    } else return;
    draw();
  });
  document.addEventListener("input", function (e) { if (e.target.id === "find") { ui.find = e.target.value; draw(); } });
  document.addEventListener("change", function (e) {
    if (e.target.id === "stg") { ui.stage = e.target.value; draw(); }
    if (e.target.id === "cur") { S.cur = e.target.value; save(); draw(); }
  });
  document.addEventListener("submit", function (e) {
    if (e.target.id !== "f") return;
    e.preventDefault();
    var d = {}; Array.prototype.forEach.call(e.target.elements, function (el) { if (el.name) d[el.name] = el.value; });
    var c = clean(d);
    if (c.err) { q("#ferr").textContent = c.err; return; }
    if (ui.edit === "new") { c.row.id = C.id(); S.rows.push(c.row); }
    else S.rows = S.rows.map(function (r) { return r.id === ui.edit ? Object.assign({}, r, c.row, { sample: false }) : r; });
    ui.edit = null; save(); C.say(t("Saved.")); draw();
  });

  C.csvPanel(q("#csv"), {
    name: "crm-contacts.csv", cols: COLS,
    rows: function () { return S.rows.map(function (r) { return { name: r.name, company: r.company, email: r.email, phone: r.phone, stage: r.stage, value: r.value || "", next_followup: r.next, notes: r.notes }; }); },
    load: function (list) {
      var n = 0;
      list.forEach(function (o) {
        var name = (o.name || "").slice(0, 120); if (!name) return;
        var v = o.value ? C.num(o.value) : 0, st = (o.stage || "").toLowerCase();
        S.rows.push({ id: C.id(), name: name, company: (o.company || "").slice(0, 120), email: (o.email || "").slice(0, 160), phone: (o.phone || "").slice(0, 40), stage: STAGES.indexOf(st) > -1 ? st : "lead", value: isNaN(v) ? 0 : v, next: C.toDate(o.next_followup || o.next || ""), notes: (o.notes || "").slice(0, 2000) });
        n++;
      });
      if (n) { save(); draw(); }
      return n;
    }
  });

  C.translateDom();
  C.keepsNote(q("#keeps"), store);
  C.currencyGate(q("#gate"), S.cur, function (c) { S.cur = c; save(); q("#main").hidden = false; draw(); });
  q("#main").hidden = !S.cur;
  if (S.cur) draw();
})();
