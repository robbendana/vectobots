/* Income and expenses: a record keeper with monthly profit. NOT tax or accounting advice.
   Data is kept in this browser (localStorage). Export and import with CSV. */
(function () {
  "use strict";
  var C = Core, esc = C.esc, q = C.q;
  C.setDict({
    "Income and expenses": "Ingresos y gastos",
    "Write down what comes in and what goes out, and see your profit each month. Your data stays in this browser.": "Anota lo que entra y lo que sale, y mira tu ganancia de cada mes. Tus datos se quedan en este navegador.",
    "A record keeper, not tax or accounting advice.": "Un registro, no asesoría fiscal ni contable.",
    "It adds up what you type in. It does not know your tax rules. Ask an accountant before you file or pay anything.": "Suma lo que tú escribes. No conoce tus reglas fiscales. Consulta a un contador antes de presentar o pagar algo.",
    "This is a simple starter, not a finished accounting or tax product. It keeps your data in this browser only. A shared version with sign-in and a database is a later step you can ask your Builder Bot to propose.": "Esto es un punto de partida sencillo, no un producto contable ni fiscal terminado. Guarda tus datos solo en este navegador. Una versión compartida, con inicio de sesión y base de datos, es un paso posterior que puedes pedirle a tu Bot Builder.",
    "Settings": "Ajustes", "Currency": "Moneda", "Amounts are not converted when you change the currency.": "Los montos no se convierten al cambiar la moneda.", "Month": "Mes",
    "Entries": "Movimientos", "By month": "Por mes", "By category": "Por categoría", "Add entry": "Agregar movimiento", "Edit entry": "Editar movimiento",
    "Date": "Fecha", "Type": "Tipo", "Income": "Ingreso", "Expense": "Gasto", "Category": "Categoría", "Description": "Descripción", "Amount": "Monto", "Expenses": "Gastos", "Profit": "Ganancia", "Loss": "Pérdida",
    "Save": "Guardar", "Cancel": "Cancelar", "Edit": "Editar", "Delete": "Eliminar", "Tap again to delete": "Toca otra vez para eliminar", "Sample": "Ejemplo",
    "Sales": "Ventas", "Services": "Servicios", "Other income": "Otros ingresos", "Rent": "Renta", "Software": "Software", "Travel": "Viajes", "Supplies": "Materiales", "Marketing": "Mercadotecnia", "Professional fees": "Honorarios profesionales", "Other": "Otros",
    "No entries yet. Add the first one.": "Aún no hay movimientos. Agrega el primero.", "No entries in this month.": "No hay movimientos en este mes.", "All months": "Todos los meses",
    "Total": "Total", "Share": "Parte", "The date must look like 2026-03-31.": "La fecha debe verse así: 2026-03-31.", "The amount must be a number above zero.": "El monto debe ser un número mayor que cero.", "Saved.": "Guardado.", "Deleted.": "Eliminado.",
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
  var CATS = { income: ["Sales", "Services", "Other income"], expense: ["Rent", "Software", "Travel", "Supplies", "Marketing", "Professional fees", "Other"] };
  var store = C.store("books");
  var S = store.load({ cur: "", rows: [], seeded: false });
  if (!Array.isArray(S.rows)) S.rows = [];
  var ui = { tab: "entries", month: "", edit: null, del: null };

  if (!S.seeded) {
    var d = C.today(), m0 = d.slice(0, 7);
    var back = function (n) { var x = new Date(d + "T00:00:00Z"); x.setUTCDate(1); x.setUTCMonth(x.getUTCMonth() - n); return x.toISOString().slice(0, 7); };
    var r = function (ym, day, type, cat, desc, amt) { return { id: C.id(), date: ym + "-" + day, type: type, cat: cat, desc: desc, amt: amt, sample: true }; };
    S.rows = [
      r(m0, "01", "income", "Services", "Coaching package", 9000), r(m0, "02", "expense", "Rent", "Office", 2500), r(m0, "03", "expense", "Software", "Scheduling tool", 400),
      r(back(1), "05", "income", "Services", "Workshop", 12000), r(back(1), "09", "expense", "Marketing", "Event table", 1800), r(back(1), "15", "expense", "Rent", "Office", 2500),
      r(back(2), "04", "income", "Sales", "Workbook sales", 3200), r(back(2), "11", "expense", "Travel", "Train tickets", 950)
    ];
    S.seeded = true; store.save(S);
  }
  function save() { var ok = store.save(S); C.keepsNote(q("#keeps"), store); C.afterSave(store, ok); }
  function months() {
    var m = {}; S.rows.forEach(function (r) { m[r.date.slice(0, 7)] = 1; });
    var cur = C.today().slice(0, 7); m[cur] = 1;
    return Object.keys(m).sort().reverse();
  }
  function sum(rows, type) { return rows.filter(function (r) { return r.type === type; }).reduce(function (a, r) { return a + r.amt; }, 0); }
  function inMonth() { return S.rows.filter(function (r) { return !ui.month || r.date.slice(0, 7) === ui.month; }); }
  function typeName(x) { return x === "income" ? t("Income") : t("Expense"); }
  function profitHtml(p) { return '<span class="' + (p >= 0 ? "pos" : "neg") + '">' + esc(C.money(p, S.cur)) + "</span>"; }

  function cards() {
    var rs = inMonth(), i = sum(rs, "income"), e = sum(rs, "expense"), p = i - e;
    return '<div class="cards"><div class="card"><div class="muted">' + esc(t("Income")) + '</div><div class="big">' + esc(C.money(i, S.cur)) + '</div></div><div class="card"><div class="muted">' + esc(t("Expenses")) + '</div><div class="big">' + esc(C.money(e, S.cur)) + '</div></div><div class="card"><div class="muted">' + esc(p >= 0 ? t("Profit") : t("Loss")) + '</div><div class="big">' + profitHtml(p) + "</div></div></div>";
  }

  function form() {
    var e = ui.edit, r = (e !== "new" && S.rows.filter(function (x) { return x.id === e; })[0]) || {};
    var type = r.type || "income";
    var all = CATS.income.concat(CATS.expense).map(function (c) { return t(c); });
    return '<form class="card" id="f" novalidate><h2>' + esc(e === "new" ? t("Add entry") : t("Edit entry")) + '</h2><div class="grid">' +
      '<label class="f"><span>' + esc(t("Date")) + '</span><input name="date" type="date" required value="' + esc(r.date || C.today()) + '"></label>' +
      '<label class="f"><span>' + esc(t("Type")) + '</span><select name="type"><option value="income"' + (type === "income" ? " selected" : "") + ">" + esc(t("Income")) + '</option><option value="expense"' + (type === "expense" ? " selected" : "") + ">" + esc(t("Expense")) + "</option></select></label>" +
      '<label class="f"><span>' + esc(t("Category")) + '</span><input name="cat" maxlength="60" list="cats" autocomplete="off" value="' + esc(r.cat ? (CATS.income.concat(CATS.expense).indexOf(r.cat) > -1 ? t(r.cat) : r.cat) : "") + '"></label>' +
      '<label class="f"><span>' + esc(t("Amount")) + '</span><input name="amt" inputmode="decimal" required value="' + esc(r.amt || "") + '"></label>' +
      '<label class="f wide"><span>' + esc(t("Description")) + '</span><input name="desc" maxlength="200" value="' + esc(r.desc || "") + '"></label></div>' +
      '<datalist id="cats">' + all.map(function (c) { return '<option value="' + esc(c) + '">'; }).join("") + '</datalist><p class="status bad" id="ferr" role="alert"></p>' +
      '<div class="row"><button type="submit" class="primary">' + esc(t("Save")) + '</button><button type="button" data-a="cancel">' + esc(t("Cancel")) + "</button></div></form>";
  }

  function entries() {
    var rs = inMonth().slice().sort(function (a, b) { return a.date < b.date ? 1 : -1; });
    var h = '<div class="row"><button type="button" class="primary" data-a="new">' + esc(t("Add entry")) + "</button></div>" + (ui.edit ? form() : "");
    if (!S.rows.length) return h + '<p class="empty">' + esc(t("No entries yet. Add the first one.")) + "</p>";
    if (!rs.length) return h + '<p class="empty">' + esc(t("No entries in this month.")) + "</p>";
    h += '<table class="tbl"><thead><tr><th>' + esc(t("Date")) + "</th><th>" + esc(t("Category")) + "</th><th>" + esc(t("Description")) + '</th><th class="num">' + esc(t("Amount")) + "</th><th></th></tr></thead><tbody>";
    rs.forEach(function (r) {
      var cat = CATS.income.concat(CATS.expense).indexOf(r.cat) > -1 ? t(r.cat) : r.cat;
      h += '<tr><td data-l="' + esc(t("Date")) + '">' + esc(C.dateText(r.date)) + (r.sample ? ' <span class="chip">' + esc(t("Sample")) + "</span>" : "") + '</td><td data-l="' + esc(t("Category")) + '"><span class="chip">' + esc(cat || typeName(r.type)) + '</span></td><td data-l="' + esc(t("Description")) + '">' + esc(r.desc) + '</td>' +
        '<td class="num ' + (r.type === "income" ? "pos" : "neg") + '" data-l="' + esc(t("Amount")) + '">' + (r.type === "income" ? "+" : "−") + esc(C.money(r.amt, S.cur)) + '</td><td><div class="row"><button type="button" data-a="edit" data-id="' + esc(r.id) + '">' + esc(t("Edit")) + '</button><button type="button" class="danger" data-a="del" data-id="' + esc(r.id) + '">' + esc(ui.del === r.id ? t("Tap again to delete") : t("Delete")) + "</button></div></td></tr>";
    });
    return h + "</tbody></table>";
  }

  function byMonth() {
    var h = '<table class="tbl"><thead><tr><th>' + esc(t("Month")) + '</th><th class="num">' + esc(t("Income")) + '</th><th class="num">' + esc(t("Expenses")) + '</th><th class="num">' + esc(t("Profit")) + "</th></tr></thead><tbody>";
    var ti = 0, te = 0;
    months().forEach(function (m) {
      var rs = S.rows.filter(function (r) { return r.date.slice(0, 7) === m; }), i = sum(rs, "income"), e = sum(rs, "expense"); ti += i; te += e;
      h += '<tr><td data-l="' + esc(t("Month")) + '">' + esc(C.monthText(m)) + '</td><td class="num" data-l="' + esc(t("Income")) + '">' + esc(C.money(i, S.cur)) + '</td><td class="num" data-l="' + esc(t("Expenses")) + '">' + esc(C.money(e, S.cur)) + '</td><td class="num" data-l="' + esc(t("Profit")) + '">' + profitHtml(i - e) + "</td></tr>";
    });
    return h + '<tr><td data-l="' + esc(t("Month")) + '"><b>' + esc(t("Total")) + '</b></td><td class="num"><b>' + esc(C.money(ti, S.cur)) + '</b></td><td class="num"><b>' + esc(C.money(te, S.cur)) + '</b></td><td class="num"><b>' + profitHtml(ti - te) + "</b></td></tr></tbody></table>";
  }

  function byCat() {
    var rs = inMonth(), out = "";
    ["income", "expense"].forEach(function (type) {
      var m = {}, tot = 0;
      rs.filter(function (r) { return r.type === type; }).forEach(function (r) { var k = r.cat || typeName(type); m[k] = (m[k] || 0) + r.amt; tot += r.amt; });
      out += "<h2>" + esc(type === "income" ? t("Income") : t("Expenses")) + '</h2><table class="tbl"><thead><tr><th>' + esc(t("Category")) + '</th><th class="num">' + esc(t("Amount")) + '</th><th class="num">' + esc(t("Share")) + "</th></tr></thead><tbody>";
      Object.keys(m).sort(function (a, b) { return m[b] - m[a]; }).forEach(function (k) {
        var cat = CATS.income.concat(CATS.expense).indexOf(k) > -1 ? t(k) : k;
        out += '<tr><td data-l="' + esc(t("Category")) + '">' + esc(cat) + '</td><td class="num" data-l="' + esc(t("Amount")) + '">' + esc(C.money(m[k], S.cur)) + '</td><td class="num" data-l="' + esc(t("Share")) + '">' + Math.round(m[k] / (tot || 1) * 100) + "%</td></tr>";
      });
      out += "</tbody></table>";
    });
    return out;
  }

  function draw() {
    var ms = months(); if (ui.month && ms.indexOf(ui.month) < 0) ui.month = "";
    if (!ui.month && !ui._set) { ui.month = ms[0]; ui._set = true; }
    q("#month").innerHTML = '<option value="">' + esc(t("All months")) + "</option>" + ms.map(function (m) { return '<option value="' + esc(m) + '"' + (ui.month === m ? " selected" : "") + ">" + esc(C.monthText(m)) + "</option>"; }).join("");
    q("#cards").innerHTML = cards();
    q("#tabs").innerHTML = [["entries", t("Entries")], ["month", t("By month")], ["cat", t("By category")]].map(function (x) { return '<button type="button" role="tab" data-a="tab" data-tab="' + x[0] + '" aria-selected="' + (ui.tab === x[0]) + '">' + esc(x[1]) + "</button>"; }).join("");
    q("#view").innerHTML = ui.tab === "entries" ? entries() : ui.tab === "month" ? byMonth() : byCat();
    C.sampleBar(q("#sample"), S.rows.some(function (r) { return r.sample; }), function () { S.rows = S.rows.filter(function (r) { return !r.sample; }); save(); draw(); });
    q("#cur").innerHTML = C.CURRENCIES.map(function (c) { return '<option value="' + c + '"' + (S.cur === c ? " selected" : "") + ">" + c + "</option>"; }).join("");
  }

  document.addEventListener("click", function (e) {
    var b = e.target.closest("[data-a]");
    if (!b || b.closest("#csv")) return;
    var a = b.getAttribute("data-a"), id = b.getAttribute("data-id");
    if (a === "tab") { ui.tab = b.getAttribute("data-tab"); ui.edit = null; }
    else if (a === "new") ui.edit = "new"; else if (a === "edit") ui.edit = id; else if (a === "cancel") ui.edit = null;
    else if (a === "del") { if (ui.del !== id) ui.del = id; else { S.rows = S.rows.filter(function (r) { return r.id !== id; }); ui.del = null; save(); C.say(t("Deleted.")); } }
    else return;
    draw();
  });
  document.addEventListener("change", function (e) {
    if (e.target.id === "month") { ui.month = e.target.value; draw(); }
    if (e.target.id === "cur") { S.cur = e.target.value; save(); draw(); }
  });
  function untranslate(c) {
    var all = CATS.income.concat(CATS.expense), hit = all.filter(function (k) { return t(k).toLowerCase() === c.toLowerCase() || k.toLowerCase() === c.toLowerCase(); })[0];
    return hit || c;
  }
  document.addEventListener("submit", function (e) {
    if (e.target.id !== "f") return;
    e.preventDefault();
    var d = {}; Array.prototype.forEach.call(e.target.elements, function (el) { if (el.name) d[el.name] = el.value; });
    var date = C.toDate(d.date), amt = C.num(d.amt);
    if (!date) { q("#ferr").textContent = t("The date must look like 2026-03-31."); return; }
    if (isNaN(amt) || amt <= 0) { q("#ferr").textContent = t("The amount must be a number above zero."); return; }
    var row = { date: date, type: d.type === "expense" ? "expense" : "income", cat: untranslate(d.cat.trim().slice(0, 60)), desc: d.desc.trim().slice(0, 200), amt: Math.round(amt * 100) / 100 };
    if (ui.edit === "new") { row.id = C.id(); S.rows.push(row); }
    else S.rows = S.rows.map(function (r) { return r.id === ui.edit ? Object.assign({}, r, row, { sample: false }) : r; });
    ui.edit = null; save(); C.say(t("Saved.")); draw();
  });

  C.csvPanel(q("#csv"), {
    name: "income-and-expenses.csv", cols: [{ k: "date" }, { k: "type" }, { k: "category" }, { k: "description" }, { k: "amount", num: true }],
    rows: function () { return S.rows.map(function (r) { return { date: r.date, type: r.type, category: r.cat, description: r.desc, amount: r.amt }; }); },
    load: function (list) {
      var n = 0;
      list.forEach(function (o) {
        var date = C.toDate(o.date || ""), amt = C.num(o.amount);
        if (!date || isNaN(amt) || amt === 0) return;
        var type = (o.type || "").toLowerCase();
        if (["income", "expense"].indexOf(type) < 0) type = amt < 0 ? "expense" : "income";
        S.rows.push({ id: C.id(), date: date, type: type, cat: (o.category || "").slice(0, 60), desc: (o.description || "").slice(0, 200), amt: Math.round(Math.abs(amt) * 100) / 100 });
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
