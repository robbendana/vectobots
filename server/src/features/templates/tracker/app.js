/* Client tracker: who, status, last contact and what is waiting on whom.
   Data is kept in this browser (localStorage). Export and import with CSV. */
(function () {
  "use strict";
  var C = Core, esc = C.esc, q = C.q;
  C.setDict({
    "Client tracker": "Seguimiento de clientes",
    "Who you work with, where it stands and who is waiting on whom. Your data stays in this browser.": "Con quién trabajas, en qué va todo y quién espera a quién. Tus datos se quedan en este navegador.",
    "This is a simple starter, not a finished product. It keeps your data in this browser only. A shared version with sign-in and a database is a later step you can ask your Builder Bot to propose.": "Esto es un punto de partida sencillo, no un producto terminado. Guarda tus datos solo en este navegador. Una versión compartida, con inicio de sesión y base de datos, es un paso posterior que puedes pedirle a tu Bot Builder.",
    "Add client": "Agregar cliente", "Edit client": "Editar cliente", "Who": "Quién", "Status": "Estado", "Last contact": "Último contacto", "Waiting on": "Esperando a", "What is waiting": "Qué está pendiente", "Notes": "Notas",
    "Active": "Activo", "Waiting": "En espera", "On hold": "En pausa", "Done": "Terminado", "Me": "Yo", "Them": "El cliente", "Nobody": "Nadie", "All": "Todos",
    "Save": "Guardar", "Cancel": "Cancelar", "Edit": "Editar", "Delete": "Eliminar", "Tap again to delete": "Toca otra vez para eliminar", "Contacted today": "Hablé hoy",
    "Waiting on me": "Esperan a que yo responda", "Waiting on them": "Espero su respuesta", "No contact in {0}+ days": "Sin contacto en {0}+ días", "Search": "Buscar",
    "Sample": "Ejemplo", "No clients yet. Add the first one.": "Aún no hay clientes. Agrega el primero.", "No client matches.": "Ningún cliente coincide.", "Needs a touch": "Necesita seguimiento",
    "Name is required.": "El nombre es obligatorio.", "The date must look like 2026-03-31.": "La fecha debe verse así: 2026-03-31.", "Saved.": "Guardado.", "Deleted.": "Eliminado.", "{0} days ago": "hace {0} días", "Today": "Hoy", "Never": "Nunca",
    "This is sample data so you can see how it works. It is not real.": "Estos son datos de ejemplo para que veas cómo funciona. No son reales.", "Clear the sample data": "Borrar los datos de ejemplo",
    "Export and import (CSV)": "Exportar e importar (CSV)", "A CSV file opens in Excel, Numbers and Google Sheets. Importing adds to what you have. Nothing is replaced.": "Un archivo CSV se abre en Excel, Numbers y Google Sheets. Al importar se agrega a lo que ya tienes. No se reemplaza nada.",
    "Download CSV": "Descargar CSV", "Show CSV text": "Mostrar texto CSV", "Import a file": "Importar un archivo", "CSV text": "Texto CSV", "Paste CSV text here": "Pega aquí el texto CSV", "Import pasted text": "Importar el texto pegado",
    "No rows found. The first line must name the columns.": "No se encontraron filas. La primera línea debe nombrar las columnas.", "Added {0}.": "Se agregaron {0}.", "Nothing could be added. Check the column names.": "No se pudo agregar nada. Revisa los nombres de las columnas.",
    "Your browser would not save a file here. The text is below. Copy it.": "Tu navegador no guardó un archivo aquí. El texto está abajo. Cópialo.", "File saved.": "Archivo guardado.", "That file is too big (2 MB at most).": "Ese archivo es muy grande (máximo 2 MB).", "The file could not be read.": "No se pudo leer el archivo.",
    "Your browser is full and could not keep this. Download the CSV now so you do not lose it.": "Tu navegador está lleno y no pudo guardar esto. Descarga ya el CSV para no perderlo.",
    "This page cannot keep your changes after you reload it. On its own address, your browser keeps them.": "Esta página no puede conservar tus cambios al recargarla. En su propia dirección, tu navegador sí los conserva."
  });
  var t = C.t, STALE = 14;
  var STATUS = ["active", "waiting", "hold", "done"], WHO = ["me", "them", "none"];
  function sName(s) { return { active: t("Active"), waiting: t("Waiting"), hold: t("On hold"), done: t("Done") }[s] || s; }
  function wName(s) { return { me: t("Me"), them: t("Them"), none: t("Nobody") }[s] || s; }
  var COLS = [{ k: "who" }, { k: "status" }, { k: "last_contact" }, { k: "waiting_on" }, { k: "waiting_for" }, { k: "notes" }];
  var store = C.store("tracker");
  var S = store.load({ rows: [], seeded: false });
  if (!Array.isArray(S.rows)) S.rows = [];
  var ui = { status: "", wait: "", find: "", edit: null, del: null };

  if (!S.seeded) {
    var d = C.today(), a = C.addDays;
    var r = function (who, status, last, on, forWhat, notes) { return { id: C.id(), who: who, status: status, last: last, on: on, forWhat: forWhat, notes: notes, sample: true }; };
    S.rows = [
      r("Ana Torres", "active", a(d, -3), "me", "Send the revised schedule", "Prefers mornings."),
      r("Marcos Díaz", "waiting", a(d, -21), "them", "Signed agreement", ""),
      r("Lucía Pérez", "active", a(d, -1), "none", "", "Next session on Friday."),
      r("Jorge Ramos", "hold", a(d, -40), "them", "Decision on the budget", "Back in the new quarter."),
      r("Sofía León", "done", a(d, -60), "none", "", "Finished. Ask for a testimonial.")
    ];
    S.seeded = true; store.save(S);
  }
  function save() { var ok = store.save(S); C.keepsNote(q("#keeps"), store); C.afterSave(store, ok); }
  function age(r) { return r.last ? C.days(r.last, C.today()) : 9999; }
  function open(r) { return r.status !== "done"; }
  function needs(r) { return open(r) && (r.on === "me" || age(r) >= STALE); }

  function form() {
    var e = ui.edit, r = (e !== "new" && S.rows.filter(function (x) { return x.id === e; })[0]) || {};
    var sel = function (k, label, list, nameFn, cur) { return '<label class="f"><span>' + esc(label) + '</span><select name="' + k + '">' + list.map(function (s) { return '<option value="' + s + '"' + (cur === s ? " selected" : "") + ">" + esc(nameFn(s)) + "</option>"; }).join("") + "</select></label>"; };
    return '<form class="card" id="f" novalidate><h2>' + esc(e === "new" ? t("Add client") : t("Edit client")) + '</h2><div class="grid">' +
      '<label class="f"><span>' + esc(t("Who")) + '</span><input name="who" maxlength="120" required autocomplete="off" value="' + esc(r.who || "") + '"></label>' +
      sel("status", t("Status"), STATUS, sName, r.status || "active") +
      '<label class="f"><span>' + esc(t("Last contact")) + '</span><input name="last" type="date" value="' + esc(r.last || "") + '"></label>' +
      sel("on", t("Waiting on"), WHO, wName, r.on || "none") +
      '<label class="f wide"><span>' + esc(t("What is waiting")) + '</span><input name="forWhat" maxlength="200" value="' + esc(r.forWhat || "") + '"></label>' +
      '<label class="f wide"><span>' + esc(t("Notes")) + '</span><textarea name="notes" rows="3" maxlength="2000">' + esc(r.notes || "") + "</textarea></label></div>" +
      '<p class="status bad" id="ferr" role="alert"></p><div class="row"><button type="submit" class="primary">' + esc(t("Save")) + '</button><button type="button" data-a="cancel">' + esc(t("Cancel")) + "</button></div></form>";
  }

  function view() {
    var op = S.rows.filter(open);
    var cards = [[t("Active"), S.rows.filter(function (r) { return r.status === "active"; }).length], [t("Waiting on me"), op.filter(function (r) { return r.on === "me"; }).length], [t("Waiting on them"), op.filter(function (r) { return r.on === "them"; }).length], [t("No contact in {0}+ days", STALE), op.filter(function (r) { return age(r) >= STALE; }).length]];
    var h = '<div class="cards">' + cards.map(function (c) { return '<div class="card"><div class="muted">' + esc(c[0]) + '</div><div class="big">' + c[1] + "</div></div>"; }).join("") + "</div>";
    var f = ui.find.toLowerCase();
    var rows = S.rows.filter(function (r) {
      return (!ui.status || r.status === ui.status) && (!ui.wait || r.on === ui.wait) && (!f || [r.who, r.forWhat, r.notes].join(" ").toLowerCase().indexOf(f) > -1);
    }).sort(function (x, y) { return (needs(y) ? 1 : 0) - (needs(x) ? 1 : 0) || age(y) - age(x); });
    h += '<div class="row"><button type="button" class="primary" data-a="new">' + esc(t("Add client")) + "</button>" +
      '<input type="search" id="find" aria-label="' + esc(t("Search")) + '" placeholder="' + esc(t("Search")) + '" value="' + esc(ui.find) + '">' +
      '<select id="st" aria-label="' + esc(t("Status")) + '"><option value="">' + esc(t("All")) + "</option>" + STATUS.map(function (s) { return '<option value="' + s + '"' + (ui.status === s ? " selected" : "") + ">" + esc(sName(s)) + "</option>"; }).join("") + "</select>" +
      '<select id="wt" aria-label="' + esc(t("Waiting on")) + '"><option value="">' + esc(t("Waiting on")) + ": " + esc(t("All")) + "</option>" + WHO.map(function (s) { return '<option value="' + s + '"' + (ui.wait === s ? " selected" : "") + ">" + esc(wName(s)) + "</option>"; }).join("") + "</select></div>";
    if (ui.edit) h += form();
    if (!S.rows.length) return h + '<p class="empty">' + esc(t("No clients yet. Add the first one.")) + "</p>";
    if (!rows.length) return h + '<p class="empty">' + esc(t("No client matches.")) + "</p>";
    h += '<table class="tbl"><thead><tr><th>' + esc(t("Who")) + "</th><th>" + esc(t("Status")) + "</th><th>" + esc(t("Last contact")) + "</th><th>" + esc(t("Waiting on")) + "</th><th>" + esc(t("What is waiting")) + "</th><th></th></tr></thead><tbody>";
    rows.forEach(function (r) {
      var n = age(r), ago = !r.last ? t("Never") : n === 0 ? t("Today") : t("{0} days ago", n);
      h += '<tr><td data-l="' + esc(t("Who")) + '"><b>' + esc(r.who) + "</b>" + (r.sample ? ' <span class="chip">' + esc(t("Sample")) + "</span>" : "") + (needs(r) ? ' <span class="chip need">' + esc(t("Needs a touch")) + "</span>" : "") + (r.notes ? '<div class="muted">' + esc(r.notes) + "</div>" : "") + "</td>" +
        '<td data-l="' + esc(t("Status")) + '"><span class="chip">' + esc(sName(r.status)) + '</span></td><td data-l="' + esc(t("Last contact")) + '">' + esc(r.last ? C.dateText(r.last) + " · " + ago : ago) + '</td><td data-l="' + esc(t("Waiting on")) + '">' + esc(wName(r.on)) + '</td><td data-l="' + esc(t("What is waiting")) + '">' + esc(r.forWhat) + "</td>" +
        '<td><div class="row"><button type="button" data-a="touch" data-id="' + esc(r.id) + '">' + esc(t("Contacted today")) + '</button><button type="button" data-a="edit" data-id="' + esc(r.id) + '">' + esc(t("Edit")) + '</button><button type="button" class="danger" data-a="del" data-id="' + esc(r.id) + '">' + esc(ui.del === r.id ? t("Tap again to delete") : t("Delete")) + "</button></div></td></tr>";
    });
    return h + "</tbody></table>";
  }

  function draw() {
    var keep = document.activeElement && document.activeElement.id === "find";
    q("#view").innerHTML = view();
    if (keep) { var f = q("#find"); if (f) { f.focus(); f.setSelectionRange(f.value.length, f.value.length); } }
    C.sampleBar(q("#sample"), S.rows.some(function (r) { return r.sample; }), function () { S.rows = S.rows.filter(function (r) { return !r.sample; }); save(); draw(); });
  }

  document.addEventListener("click", function (e) {
    var b = e.target.closest("[data-a]");
    if (!b || b.closest("#csv")) return;
    var a = b.getAttribute("data-a"), id = b.getAttribute("data-id");
    if (a === "new") ui.edit = "new"; else if (a === "edit") ui.edit = id; else if (a === "cancel") ui.edit = null;
    else if (a === "touch") { S.rows.forEach(function (r) { if (r.id === id) { r.last = C.today(); r.sample = false; } }); save(); }
    else if (a === "del") { if (ui.del !== id) ui.del = id; else { S.rows = S.rows.filter(function (r) { return r.id !== id; }); ui.del = null; save(); C.say(t("Deleted.")); } }
    else return;
    draw();
  });
  document.addEventListener("input", function (e) { if (e.target.id === "find") { ui.find = e.target.value; draw(); } });
  document.addEventListener("change", function (e) {
    if (e.target.id === "st") { ui.status = e.target.value; draw(); }
    if (e.target.id === "wt") { ui.wait = e.target.value; draw(); }
  });
  document.addEventListener("submit", function (e) {
    if (e.target.id !== "f") return;
    e.preventDefault();
    var d = {}; Array.prototype.forEach.call(e.target.elements, function (el) { if (el.name) d[el.name] = el.value; });
    if (!d.who.trim()) { q("#ferr").textContent = t("Name is required."); return; }
    var last = d.last.trim() ? C.toDate(d.last) : "";
    if (d.last.trim() && !last) { q("#ferr").textContent = t("The date must look like 2026-03-31."); return; }
    var row = { who: d.who.trim().slice(0, 120), status: STATUS.indexOf(d.status) > -1 ? d.status : "active", last: last, on: WHO.indexOf(d.on) > -1 ? d.on : "none", forWhat: d.forWhat.trim().slice(0, 200), notes: d.notes.trim().slice(0, 2000) };
    if (ui.edit === "new") { row.id = C.id(); S.rows.push(row); }
    else S.rows = S.rows.map(function (r) { return r.id === ui.edit ? Object.assign({}, r, row, { sample: false }) : r; });
    ui.edit = null; save(); C.say(t("Saved.")); draw();
  });

  C.csvPanel(q("#csv"), {
    name: "client-tracker.csv", cols: COLS,
    rows: function () { return S.rows.map(function (r) { return { who: r.who, status: r.status, last_contact: r.last, waiting_on: r.on, waiting_for: r.forWhat, notes: r.notes }; }); },
    load: function (list) {
      var n = 0;
      list.forEach(function (o) {
        var who = (o.who || o.name || "").slice(0, 120); if (!who) return;
        var st = (o.status || "").toLowerCase(), on = (o.waiting_on || "").toLowerCase();
        S.rows.push({ id: C.id(), who: who, status: STATUS.indexOf(st) > -1 ? st : "active", last: C.toDate(o.last_contact || ""), on: WHO.indexOf(on) > -1 ? on : "none", forWhat: (o.waiting_for || "").slice(0, 200), notes: (o.notes || "").slice(0, 2000) });
        n++;
      });
      if (n) { save(); draw(); }
      return n;
    }
  });
  C.translateDom();
  C.keepsNote(q("#keeps"), store);
  q("#gate").hidden = true;
  q("#main").hidden = false;
  draw();
})();
