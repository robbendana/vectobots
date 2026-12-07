/* KPI dashboard: a few numbers typed or imported from CSV, simple charts, week and month compare.
   Data is kept in this browser (localStorage). */
(function () {
  "use strict";
  var C = Core, esc = C.esc, q = C.q;
  C.setDict({
    "KPI dashboard": "Panel de indicadores",
    "A few numbers you type in or import, with simple charts and a week or month compare. Your data stays in this browser.": "Unos pocos números que escribes o importas, con gráficas sencillas y una comparación por semana o mes. Tus datos se quedan en este navegador.",
    "This is a simple starter, not a finished product. It keeps your data in this browser only. A shared version with sign-in and a database is a later step you can ask your Builder Bot to propose.": "Esto es un punto de partida sencillo, no un producto terminado. Guarda tus datos solo en este navegador. Una versión compartida, con inicio de sesión y base de datos, es un paso posterior que puedes pedirle a tu Bot Builder.",
    "Add a number": "Agregar un número", "Add a measure": "Agregar una medida", "Week": "Semana", "Month": "Mes", "Compare by": "Comparar por", "This week": "Esta semana", "Last week": "Semana pasada", "This month": "Este mes", "Last month": "Mes pasado",
    "Measure": "Medida", "Date": "Fecha", "Value": "Valor", "Name": "Nombre", "How to count it": "Cómo contarlo", "Add up the numbers": "Sumar los números", "Use the latest number": "Usar el último número", "Unit (optional)": "Unidad (opcional)",
    "Save": "Guardar", "Cancel": "Cancelar", "Delete": "Eliminar", "Tap again to delete": "Toca otra vez para eliminar", "Sample": "Ejemplo", "Saved.": "Guardado.", "Deleted.": "Eliminado.",
    "No data": "Sin datos", "Up {0}%": "Sube {0}%", "Down {0}%": "Baja {0}%", "No change": "Sin cambio", "No earlier number to compare": "No hay un número anterior para comparar", "Last 8 periods": "Últimos 8 periodos",
    "Add a measure first.": "Primero agrega una medida.", "Name is required.": "El nombre es obligatorio.", "The date must look like 2026-03-31.": "La fecha debe verse así: 2026-03-31.", "The value must be a number.": "El valor debe ser un número.",
    "No measures yet. Add the first one.": "Aún no hay medidas. Agrega la primera.", "Remove this measure": "Quitar esta medida", "Chart of {0}": "Gráfica de {0}", "Numbers for {0}": "Números de {0}",
    "Sales": "Ventas", "New clients": "Clientes nuevos", "Sessions held": "Sesiones realizadas", "Newsletter readers": "Lectores del boletín",
    "This is sample data so you can see how it works. It is not real.": "Estos son datos de ejemplo para que veas cómo funciona. No son reales.", "Clear the sample data": "Borrar los datos de ejemplo",
    "Export and import (CSV)": "Exportar e importar (CSV)", "A CSV file opens in Excel, Numbers and Google Sheets. Importing adds to what you have. Nothing is replaced.": "Un archivo CSV se abre en Excel, Numbers y Google Sheets. Al importar se agrega a lo que ya tienes. No se reemplaza nada.",
    "Download CSV": "Descargar CSV", "Show CSV text": "Mostrar texto CSV", "Import a file": "Importar un archivo", "CSV text": "Texto CSV", "Paste CSV text here": "Pega aquí el texto CSV", "Import pasted text": "Importar el texto pegado",
    "No rows found. The first line must name the columns.": "No se encontraron filas. La primera línea debe nombrar las columnas.", "Added {0}.": "Se agregaron {0}.", "Nothing could be added. Check the column names.": "No se pudo agregar nada. Revisa los nombres de las columnas.",
    "Your browser would not save a file here. The text is below. Copy it.": "Tu navegador no guardó un archivo aquí. El texto está abajo. Cópialo.", "File saved.": "Archivo guardado.", "That file is too big (2 MB at most).": "Ese archivo es muy grande (máximo 2 MB).", "The file could not be read.": "No se pudo leer el archivo.",
    "Your browser is full and could not keep this. Download the CSV now so you do not lose it.": "Tu navegador está lleno y no pudo guardar esto. Descarga ya el CSV para no perderlo.",
    "This page cannot keep your changes after you reload it. On its own address, your browser keeps them.": "Esta página no puede conservar tus cambios al recargarla. En su propia dirección, tu navegador sí los conserva."
  });
  var t = C.t;
  var store = C.store("kpi");
  var S = store.load({ metrics: [], points: [], seeded: false });
  if (!Array.isArray(S.metrics)) S.metrics = [];
  if (!Array.isArray(S.points)) S.points = [];
  var ui = { per: "week", form: "", del: null };

  if (!S.seeded) {
    var today = C.today();
    var mk = function (name, how, unit, vals) {
      var m = { id: C.id(), name: name, how: how, unit: unit, sample: true };
      S.metrics.push(m);
      vals.forEach(function (v, i) { if (v != null) S.points.push({ id: C.id(), m: m.id, date: C.addDays(today, -i * 4), v: v, sample: true }); });
    };
    mk("Sales", "sum", "", [1200, 900, 1500, 800, 1100, 700, 950, 600, 1000, 500, 800, 450, 700, 400, 650, 300, 500, 250, 450, 200]);
    mk("New clients", "sum", "", [2, 1, 3, 1, 2, 1, 2, 1, 1, 0, 2, 1, 1, 1, 1, 0]);
    mk("Newsletter readers", "latest", "", [420, 415, 410, 400, 395, 390, 380, 370, 360, 350, 345, 340]);
    S.seeded = true; store.save(S);
  }
  function save() { var ok = store.save(S); C.keepsNote(q("#keeps"), store); C.afterSave(store, ok); }
  function name(m) { return m.sample && ["Sales", "New clients", "Sessions held", "Newsletter readers"].indexOf(m.name) > -1 ? t(m.name) : m.name; }

  // The first day of the week (Monday) for a date, or the month "YYYY-MM".
  function key(date, per) {
    if (per === "month") return date.slice(0, 7);
    var d = new Date(date + "T00:00:00Z"), dow = (d.getUTCDay() + 6) % 7;
    return C.addDays(date, -dow);
  }
  function step(k, per, n) {
    if (per === "week") return C.addDays(k, 7 * n);
    var d = new Date(k + "-01T00:00:00Z"); d.setUTCMonth(d.getUTCMonth() + n); return d.toISOString().slice(0, 7);
  }
  function value(m, k, per) {
    var ps = S.points.filter(function (p) { return p.m === m.id && key(p.date, per) === k; });
    if (!ps.length) return null;
    if (m.how === "latest") return ps.sort(function (a, b) { return a.date < b.date ? 1 : -1; })[0].v;
    return ps.reduce(function (a, p) { return a + p.v; }, 0);
  }
  function label(k, per) { return per === "month" ? C.monthText(k).split(" ")[0].slice(0, 3) : C.dateText(k).replace(/,? \d{4}$/, ""); }

  function chart(m, k0, per) {
    var ks = [], i; for (i = 7; i >= 0; i--) ks.push(step(k0, per, -i));
    var vs = ks.map(function (k) { return value(m, k, per); }), max = Math.max.apply(null, vs.map(function (v) { return v || 0; })) || 1;
    var W = 320, H = 110, bw = 26, gap = (W - bw * 8) / 9, svg = "";
    vs.forEach(function (v, j) {
      var h = v == null ? 0 : Math.max(2, Math.round((v / max) * (H - 28))), x = Math.round(gap + j * (bw + gap));
      svg += '<rect class="bx" x="' + x + '" y="' + (H - 16 - h) + '" width="' + bw + '" height="' + h + '" rx="2"' + (j === 7 ? "" : ' opacity=".55"') + '><title>' + esc(label(ks[j], per) + ": " + (v == null ? t("No data") : C.number(v))) + "</title></rect>";
      if (j === 0 || j === 7) svg += '<text x="' + (x + bw / 2) + '" y="' + (H - 3) + '" text-anchor="middle">' + esc(label(ks[j], per)) + "</text>";
    });
    svg += '<line class="ax" x1="0" x2="' + W + '" y1="' + (H - 16) + '" y2="' + (H - 16) + '"/>';
    var desc = t("Chart of {0}", name(m)) + ": " + ks.map(function (k, j) { return label(k, per) + " " + (vs[j] == null ? t("No data") : C.number(vs[j])); }).join(", ");
    return '<svg class="chart" viewBox="0 0 ' + W + " " + H + '" role="img" aria-label="' + esc(desc) + '">' + svg + "</svg>";
  }

  function card(m) {
    var k = key(C.today(), ui.per), prev = step(k, ui.per, -1), cur = value(m, k, ui.per), was = value(m, prev, ui.per);
    var change = "", cls = "";
    if (cur != null && was != null && was !== 0) {
      var p = Math.round((cur - was) / Math.abs(was) * 100);
      change = p > 0 ? t("Up {0}%", p) : p < 0 ? t("Down {0}%", -p) : t("No change"); cls = p > 0 ? "pos" : p < 0 ? "neg" : "";
    } else change = t("No earlier number to compare");
    var unit = m.unit ? " " + esc(m.unit) : "";
    return '<section class="card" aria-label="' + esc(name(m)) + '"><div class="row" style="justify-content:space-between;margin-top:0"><h2 style="margin:0">' + esc(name(m)) + (m.sample ? ' <span class="chip">' + esc(t("Sample")) + "</span>" : "") + '</h2><button type="button" class="danger" data-a="delm" data-id="' + esc(m.id) + '">' + esc(ui.del === m.id ? t("Tap again to delete") : t("Remove this measure")) + "</button></div>" +
      '<div class="grid" style="margin-top:.5rem"><div><div class="muted">' + esc(ui.per === "week" ? t("This week") : t("This month")) + '</div><div class="big">' + (cur == null ? "–" : esc(C.number(cur)) + unit) + '</div></div><div><div class="muted">' + esc(ui.per === "week" ? t("Last week") : t("Last month")) + '</div><div class="big">' + (was == null ? "–" : esc(C.number(was)) + unit) + '</div></div></div><div class="' + cls + '" style="font-weight:600;margin:.25rem 0 .5rem">' + esc(change) + '</div>' +
      '<div class="muted">' + esc(t("Last 8 periods")) + "</div>" + chart(m, k, ui.per) + "</section>";
  }

  function forms() {
    if (ui.form === "m") {
      return '<form class="card" id="fm" novalidate><h2>' + esc(t("Add a measure")) + '</h2><div class="grid"><label class="f"><span>' + esc(t("Name")) + '</span><input name="name" maxlength="60" required autocomplete="off"></label>' +
        '<label class="f"><span>' + esc(t("How to count it")) + '</span><select name="how"><option value="sum">' + esc(t("Add up the numbers")) + '</option><option value="latest">' + esc(t("Use the latest number")) + "</option></select></label>" +
        '<label class="f"><span>' + esc(t("Unit (optional)")) + '</span><input name="unit" maxlength="12"></label></div><p class="status bad" id="ferr" role="alert"></p><div class="row"><button type="submit" class="primary">' + esc(t("Save")) + '</button><button type="button" data-a="cancel">' + esc(t("Cancel")) + "</button></div></form>";
    }
    if (ui.form === "v") {
      if (!S.metrics.length) return '<p class="notice">' + esc(t("Add a measure first.")) + "</p>";
      return '<form class="card" id="fv" novalidate><h2>' + esc(t("Add a number")) + '</h2><div class="grid"><label class="f"><span>' + esc(t("Measure")) + '</span><select name="m">' + S.metrics.map(function (m) { return '<option value="' + esc(m.id) + '">' + esc(name(m)) + "</option>"; }).join("") + "</select></label>" +
        '<label class="f"><span>' + esc(t("Date")) + '</span><input name="date" type="date" required value="' + esc(C.today()) + '"></label><label class="f"><span>' + esc(t("Value")) + '</span><input name="v" inputmode="decimal" required autocomplete="off"></label></div>' +
        '<p class="status bad" id="ferr" role="alert"></p><div class="row"><button type="submit" class="primary">' + esc(t("Save")) + '</button><button type="button" data-a="cancel">' + esc(t("Cancel")) + "</button></div></form>";
    }
    return "";
  }

  function draw() {
    q("#per").innerHTML = [["week", t("Week")], ["month", t("Month")]].map(function (x) { return '<button type="button" data-a="per" data-per="' + x[0] + '" aria-pressed="' + (ui.per === x[0]) + '">' + esc(x[1]) + "</button>"; }).join("");
    q("#forms").innerHTML = forms();
    q("#view").innerHTML = S.metrics.length ? S.metrics.map(card).join("") : '<p class="empty">' + esc(t("No measures yet. Add the first one.")) + "</p>";
    C.sampleBar(q("#sample"), S.metrics.some(function (m) { return m.sample; }) || S.points.some(function (p) { return p.sample; }), function () {
      // The person's own numbers stay: a measure that holds one is kept, and it stops being a sample.
      var real = {};
      S.points.forEach(function (p) { if (!p.sample) real[p.m] = 1; });
      S.metrics = S.metrics.filter(function (m) { return !m.sample || real[m.id]; });
      S.metrics.forEach(function (m) { if (real[m.id]) m.sample = false; });
      S.points = S.points.filter(function (p) { return !p.sample; });
      save(); draw();
    });
  }

  document.addEventListener("click", function (e) {
    var b = e.target.closest("[data-a]");
    if (!b || b.closest("#csv")) return;
    var a = b.getAttribute("data-a"), id = b.getAttribute("data-id");
    if (a === "per") ui.per = b.getAttribute("data-per");
    else if (a === "addv") ui.form = "v"; else if (a === "addm") ui.form = "m"; else if (a === "cancel") ui.form = "";
    else if (a === "delm") { if (ui.del !== id) ui.del = id; else { S.metrics = S.metrics.filter(function (m) { return m.id !== id; }); S.points = S.points.filter(function (p) { return p.m !== id; }); ui.del = null; save(); C.say(t("Deleted.")); } }
    else return;
    draw();
  });
  document.addEventListener("submit", function (e) {
    var id = e.target.id; if (id !== "fm" && id !== "fv") return;
    e.preventDefault();
    var d = {}; Array.prototype.forEach.call(e.target.elements, function (el) { if (el.name) d[el.name] = el.value; });
    if (id === "fm") {
      if (!d.name.trim()) { q("#ferr").textContent = t("Name is required."); return; }
      S.metrics.push({ id: C.id(), name: d.name.trim().slice(0, 60), how: d.how === "latest" ? "latest" : "sum", unit: d.unit.trim().slice(0, 12) });
    } else {
      var date = C.toDate(d.date), v = C.num(d.v);
      if (!date) { q("#ferr").textContent = t("The date must look like 2026-03-31."); return; }
      if (isNaN(v)) { q("#ferr").textContent = t("The value must be a number."); return; }
      S.points.push({ id: C.id(), m: d.m, date: date, v: v });
      S.metrics.forEach(function (m) { if (m.id === d.m) m.sample = false; });
    }
    ui.form = ""; save(); C.say(t("Saved.")); draw();
  });

  C.csvPanel(q("#csv"), {
    name: "kpi-numbers.csv", cols: [{ k: "measure" }, { k: "date" }, { k: "value", num: true }],
    rows: function () { return S.points.map(function (p) { var m = S.metrics.filter(function (x) { return x.id === p.m; })[0]; return { measure: m ? m.name : "", date: p.date, value: p.v }; }); },
    load: function (list) {
      var n = 0;
      list.forEach(function (o) {
        var nm = (o.measure || o.metric || "").trim().slice(0, 60), date = C.toDate(o.date || ""), v = C.num(o.value);
        if (!nm || !date || isNaN(v)) return;
        var m = S.metrics.filter(function (x) { return x.name.toLowerCase() === nm.toLowerCase(); })[0];
        if (!m) { m = { id: C.id(), name: nm, how: "sum", unit: "" }; S.metrics.push(m); }
        S.points.push({ id: C.id(), m: m.id, date: date, v: v });
        m.sample = false;
        n++;
      });
      if (n) { save(); draw(); }
      return n;
    }
  });
  C.translateDom();
  C.keepsNote(q("#keeps"), store);
  draw();
})();
