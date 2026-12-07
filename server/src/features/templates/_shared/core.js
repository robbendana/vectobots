/* Shared helpers for the starter files. No network calls, no build step, no outside code.
   Your data stays in this browser. Nothing is sent anywhere. */
(function () {
  "use strict";
  var Core = (window.Core = {});
  var ES = {};

  Core.esc = function (s) {
    return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  };
  Core.q = function (s, r) { return (r || document).querySelector(s); };
  Core.qa = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  Core.id = function () { return Math.random().toString(36).slice(2, 10) + Date.now().toString(36).slice(-4); };

  // ---- language: ?lang=es or the browser language. Spanish is Mexican Spanish, "tú".
  Core.lang = function () {
    try {
      var p = new URLSearchParams(location.search).get("lang");
      if (p === "es" || p === "en") return p;
    } catch (e) { /* no query */ }
    return /^es/i.test(navigator.language || "") ? "es" : "en";
  };
  Core.setDict = function (es) { ES = es || {}; };
  // The English text is the key. {0}, {1} are filled in.
  Core.t = function (en) {
    var s = Core.lang() === "es" && ES[en] ? ES[en] : en;
    for (var i = 1; i < arguments.length; i++) s = s.replace("{" + (i - 1) + "}", (function (v) { return function () { return v; }; })(arguments[i]));
    return s;
  };
  Core.translateDom = function () {
    document.documentElement.lang = Core.lang();
    Core.qa("[data-i]").forEach(function (el) { el.textContent = Core.t(el.getAttribute("data-i") || el.textContent.trim()); });
    Core.qa("[data-i-ph]").forEach(function (el) { el.setAttribute("placeholder", Core.t(el.getAttribute("data-i-ph"))); });
    Core.qa("[data-i-label]").forEach(function (el) { el.setAttribute("aria-label", Core.t(el.getAttribute("data-i-label"))); });
    if (document.title) document.title = Core.t(document.title);
  };

  // ---- dates and numbers
  Core.today = function () {
    var d = new Date();
    return d.getFullYear() + "-" + ("0" + (d.getMonth() + 1)).slice(-2) + "-" + ("0" + d.getDate()).slice(-2);
  };
  Core.isDate = function (s) { return /^\d{4}-\d{2}-\d{2}$/.test(s || "") && !isNaN(Date.parse(s + "T00:00:00Z")); };
  Core.toDate = function (s) {
    s = String(s || "").trim();
    if (Core.isDate(s)) return s;
    var m = s.match(/^(\d{1,2})[\/.-](\d{1,2})[\/.-](\d{4})$/);
    if (m) { var iso = m[3] + "-" + ("0" + m[2]).slice(-2) + "-" + ("0" + m[1]).slice(-2); return Core.isDate(iso) ? iso : ""; }
    return "";
  };
  Core.days = function (a, b) { return Math.round((Date.parse(b + "T00:00:00Z") - Date.parse(a + "T00:00:00Z")) / 86400000); };
  Core.addDays = function (iso, n) { var d = new Date(Date.parse(iso + "T00:00:00Z") + n * 86400000); return d.toISOString().slice(0, 10); };
  Core.dateText = function (iso) {
    if (!Core.isDate(iso)) return "";
    try { return new Date(iso + "T00:00:00Z").toLocaleDateString(Core.lang() === "es" ? "es-MX" : "en-US", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }); } catch (e) { return iso; }
  };
  Core.monthText = function (ym) {
    try { return new Date(ym + "-01T00:00:00Z").toLocaleDateString(Core.lang() === "es" ? "es-MX" : "en-US", { month: "long", year: "numeric", timeZone: "UTC" }); } catch (e) { return ym; }
  };
  // "1,234.50", "1.234,50", "$ 12" and "-5" all work. Returns NaN when it is not a number.
  Core.num = function (s) {
    if (typeof s === "number") return s;
    s = String(s == null ? "" : s).replace(/[^\d.,\-]/g, "");
    if (!s) return NaN;
    var c = s.lastIndexOf(","), d = s.lastIndexOf(".");
    if (c > -1 && d > -1) s = c > d ? s.replace(/\./g, "").replace(",", ".") : s.replace(/,/g, "");
    else if (c > -1) s = /,\d{1,2}$/.test(s) ? s.replace(",", ".") : s.replace(/,/g, "");
    return /^-?\d*\.?\d+$/.test(s) ? parseFloat(s) : NaN;
  };
  Core.CURRENCIES = ["MXN", "USD", "EUR"];
  Core.money = function (n, cur) {
    try { return new Intl.NumberFormat(Core.lang() === "es" ? "es-MX" : "en-US", { style: "currency", currency: cur || "USD" }).format(n || 0); } catch (e) { return String(n); }
  };
  Core.number = function (n) {
    try { return new Intl.NumberFormat(Core.lang() === "es" ? "es-MX" : "en-US", { maximumFractionDigits: 2 }).format(n || 0); } catch (e) { return String(n); }
  };

  // ---- storage: this browser only. When the page may not keep data (a sandboxed preview), it says so.
  Core.store = function (app) {
    var key = "vc-start-" + app + ":" + (location.pathname || "/");
    var mem = null, ok = true;
    return {
      load: function (fallback) {
        try { var s = localStorage.getItem(key); if (s) { var v = JSON.parse(s); if (v && typeof v === "object") return v; } } catch (e) { ok = false; }
        return mem !== null ? mem : fallback;
      },
      save: function (v) {
        mem = v;
        try { localStorage.setItem(key, JSON.stringify(v)); ok = true; } catch (e) { ok = false; }
        return ok;
      },
      keeps: function () { try { localStorage.setItem(key + ":t", "1"); localStorage.removeItem(key + ":t"); return true; } catch (e) { return false; } }
    };
  };

  // After a save: a browser that does keep data but could not keep this (it is full) says so, and points to the CSV.
  Core.afterSave = function (store, ok) {
    if (!ok && store.keeps()) Core.say(Core.t("Your browser is full and could not keep this. Download the CSV now so you do not lose it."), true);
  };

  // ---- messages
  var timer = null;
  Core.say = function (msg, bad) {
    var el = Core.q("#status");
    if (!el) return;
    el.textContent = msg;
    el.className = "status" + (bad ? " bad" : "");
    clearTimeout(timer);
    timer = setTimeout(function () { el.textContent = ""; el.className = "status"; }, 6000);
  };

  // ---- CSV. Text cells that start with = + - @ get a ' in front so a spreadsheet never runs them as a formula.
  Core.csvCell = function (v, isText) {
    var s = v == null ? "" : String(v);
    if (isText && /^[=+\-@\t\r]/.test(s)) s = "'" + s;
    return /[",\n\r;]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s;
  };
  Core.csvWrite = function (rows, cols) {
    var out = [cols.map(function (c) { return Core.csvCell(c.k, true); }).join(",")];
    rows.forEach(function (r) { out.push(cols.map(function (c) { return Core.csvCell(r[c.k], !c.num); }).join(",")); });
    return "﻿" + out.join("\r\n") + "\r\n";
  };
  Core.csvRead = function (text) {
    text = String(text || "").replace(/^﻿/, "");
    var first = text.split(/\r?\n/)[0] || "";
    var sep = (first.match(/;/g) || []).length > (first.match(/,/g) || []).length ? ";" : ",";
    var rows = [], row = [], cell = "", inq = false, i, c;
    for (i = 0; i < text.length; i++) {
      c = text[i];
      if (inq) {
        if (c === '"') { if (text[i + 1] === '"') { cell += '"'; i++; } else inq = false; } else cell += c;
      } else if (c === '"') inq = true;
      else if (c === sep) { row.push(cell); cell = ""; }
      else if (c === "\n" || c === "\r") { if (c === "\r" && text[i + 1] === "\n") i++; row.push(cell); rows.push(row); row = []; cell = ""; }
      else cell += c;
    }
    if (cell !== "" || row.length) { row.push(cell); rows.push(row); }
    rows = rows.filter(function (r) { return r.some(function (x) { return String(x).trim() !== ""; }); });
    if (rows.length < 2) return [];
    var head = rows[0].map(function (h) { return String(h).trim().toLowerCase(); });
    return rows.slice(1, 5001).map(function (r) {
      var o = {};
      head.forEach(function (h, j) { o[h] = String(r[j] == null ? "" : r[j]).replace(/^'(?=[=+\-@])/, "").trim(); });
      return o;
    });
  };
  Core.download = function (name, text) {
    try {
      var a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([text], { type: "text/csv;charset=utf-8" }));
      a.download = name;
      document.body.appendChild(a); a.click(); a.remove();
      return true;
    } catch (e) { return false; }
  };

  // The CSV panel: save a file, or show the text to copy; load a file, or paste text.
  // opts: { name, cols, rows(): [], load(list) -> count }
  Core.csvPanel = function (el, opts) {
    var t = Core.t;
    el.innerHTML = '<details class="panel"><summary>' + Core.esc(t("Export and import (CSV)")) + '</summary><div class="panel-in">' +
      '<p class="muted">' + Core.esc(t("A CSV file opens in Excel, Numbers and Google Sheets. Importing adds to what you have. Nothing is replaced.")) + "</p>" +
      '<div class="row"><button type="button" data-a="dl">' + Core.esc(t("Download CSV")) + '</button><button type="button" data-a="show">' + Core.esc(t("Show CSV text")) + '</button>' +
      '<label class="btnlike"><input type="file" accept=".csv,text/csv,text/plain" data-a="file" class="vh"><span>' + Core.esc(t("Import a file")) + "</span></label></div>" +
      '<textarea rows="5" class="csvtext" aria-label="' + Core.esc(t("CSV text")) + '" placeholder="' + Core.esc(t("Paste CSV text here")) + '" spellcheck="false"></textarea>' +
      '<div class="row"><button type="button" data-a="paste">' + Core.esc(t("Import pasted text")) + "</button></div></div></details>";
    var ta = Core.q("textarea", el);
    function bring(text) {
      var list = Core.csvRead(text);
      if (!list.length) return Core.say(t("No rows found. The first line must name the columns."), true);
      var n = opts.load(list);
      Core.say(n ? t("Added {0}.", n) : t("Nothing could be added. Check the column names."), !n);
    }
    el.addEventListener("click", function (e) {
      var b = e.target.closest("button[data-a]");
      if (!b) return;
      var a = b.getAttribute("data-a");
      if (a === "dl") {
        var text = Core.csvWrite(opts.rows(), opts.cols);
        if (!Core.download(opts.name, text)) { ta.value = text; Core.say(t("Your browser would not save a file here. The text is below. Copy it."), true); } else Core.say(t("File saved."));
      } else if (a === "show") ta.value = Core.csvWrite(opts.rows(), opts.cols);
      else if (a === "paste") bring(ta.value);
    });
    Core.q('input[type="file"]', el).addEventListener("change", function (e) {
      var f = e.target.files && e.target.files[0];
      if (!f) return;
      if (f.size > 2000000) return Core.say(t("That file is too big (2 MB at most)."), true);
      var r = new FileReader();
      r.onload = function () { bring(String(r.result || "")); e.target.value = ""; };
      r.onerror = function () { Core.say(t("The file could not be read."), true); };
      r.readAsText(f);
    });
  };

  // ---- first-run currency choice (MXN, USD or EUR). Asked once; no currency is assumed.
  Core.currencyGate = function (el, current, onPick) {
    if (current) { el.hidden = true; return; }
    el.hidden = false;
    el.innerHTML = '<div class="gate"><h2>' + Core.esc(Core.t("Which currency do you use?")) + "</h2><p class=\"muted\">" + Core.esc(Core.t("Pick one. You can change it later in Settings. Amounts are not converted.")) + "</p>" +
      '<div class="row"><select aria-label="' + Core.esc(Core.t("Currency")) + '">' + Core.CURRENCIES.map(function (c) { return '<option value="' + c + '">' + c + "</option>"; }).join("") + '</select><button type="button" class="primary">' + Core.esc(Core.t("Use this currency")) + "</button></div></div>";
    Core.q("button", el).addEventListener("click", function () { onPick(Core.q("select", el).value); el.hidden = true; el.innerHTML = ""; });
  };

  // ---- the sample-data bar
  Core.sampleBar = function (el, has, clear) {
    el.hidden = !has;
    if (!has) { el.innerHTML = ""; return; }
    el.innerHTML = '<span>' + Core.esc(Core.t("This is sample data so you can see how it works. It is not real.")) + '</span><button type="button">' + Core.esc(Core.t("Clear the sample data")) + "</button>";
    Core.q("button", el).onclick = clear;
  };
  Core.keepsNote = function (el, store) {
    el.hidden = store.keeps();
    el.textContent = el.hidden ? "" : Core.t("This page cannot keep your changes after you reload it. On its own address, your browser keeps them.");
  };
})();
