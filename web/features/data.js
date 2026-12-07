// Feature: Data. A Chart view on any Sheet: pick Bars, Lines or Pie, and the numbers in the table are drawn. No Bot needed.
// - The first column names each point; every other column made of numbers is one series.
// - It draws plain SVG, so the picture and the page are the same. "Download picture" saves it as a PNG; the table itself downloads as CSV or Excel.
// - Opens from the "Chart" button in the Sheet's toolbar; the last choice is remembered per sheet on this device.
// To leave it out: remove the two lines in index.html. Sheets then work as before.
(() => {
  "use strict";
  const { esc } = MB;
  const T = { chart: "Chart", hide: "Hide chart", bars: "Bars", lines: "Lines", pie: "Pie", picture: "Download picture", noNumbers: "Put numbers in the table and they are drawn here.", chartOf: "Chart of {n} columns" };
  const fill = (s, o) => MB.t(s).replace(/\{(\w+)\}/g, (_, k) => o[k]);
  const $ = (id) => document.getElementById(id);
  const KEY = "mb.sheets.chart.";
  const mem = (id, v) => { try { if (v === undefined) return JSON.parse(localStorage.getItem(KEY + id) || "null"); localStorage.setItem(KEY + id, JSON.stringify(v)); } catch { return null; } };
  const PAL = ["#3b5b7a", "#a4673a", "#5a7d5a", "#8a5a78", "#b09a3a", "#5a8a8a"];
  const num = (s) => { const t = String(s ?? "").replace(/[\s,$%€£]/g, ""); return t !== "" && /^-?\d*\.?\d+(e-?\d+)?$/i.test(t) ? parseFloat(t) : null; };

  // The table to numbers: labels from column 1, a series for each other column that holds mostly numbers.
  function series(rows) {
    if (!rows || rows.length < 2) return null;
    const head = rows[0], body = rows.slice(1).filter((r) => r.some((c) => String(c).trim()));
    const cols = [];
    for (let c = 1; c < head.length; c++) {
      const vals = body.map((r) => num(r[c]));
      if (vals.filter((v) => v != null).length >= Math.max(1, Math.ceil(body.length / 2))) cols.push({ name: String(head[c] || `Column ${c + 1}`), vals });
    }
    if (!cols.length || !body.length) return null;
    return { labels: body.map((r, i) => String(r[0] || i + 1)), cols };
  }

  const W = 640, H = 360, M = { l: 52, r: 16, t: 16, b: 48 };
  function nice(max) { const p = 10 ** Math.floor(Math.log10(max || 1)), f = max / p; return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * p; }
  function draw(d, kind) {
    const text = (x, y, s, a = "middle", sz = 12) => `<text x="${x}" y="${y}" text-anchor="${a}" font-size="${sz}" fill="currentColor" font-family="inherit">${esc(s)}</text>`;
    const legend = d.cols.length > 1 || kind === "pie" ? "" : "";
    let g = "";
    if (kind === "pie") {
      const vals = d.labels.map((_, i) => Math.max(0, d.cols[0].vals[i] || 0)), tot = vals.reduce((a, b) => a + b, 0) || 1, cx = 200, cy = 180, r = 140;
      let a0 = -Math.PI / 2;
      vals.forEach((v, i) => { const a1 = a0 + (v / tot) * Math.PI * 2, big = a1 - a0 > Math.PI ? 1 : 0; if (v > 0) g += v === tot ? `<circle cx="${cx}" cy="${cy}" r="${r}" fill="${PAL[i % PAL.length]}"/>` : `<path d="M${cx} ${cy} L${cx + r * Math.cos(a0)} ${cy + r * Math.sin(a0)} A${r} ${r} 0 ${big} 1 ${cx + r * Math.cos(a1)} ${cy + r * Math.sin(a1)}Z" fill="${PAL[i % PAL.length]}" stroke="var(--bg-1,#fff)" stroke-width="2"/>`; a0 = a1; });
      g += d.labels.slice(0, 14).map((l, i) => `<rect x="380" y="${30 + i * 22}" width="12" height="12" rx="2" fill="${PAL[i % PAL.length]}"/>${text(398, 41 + i * 22, `${l} ${vals[i] ? Math.round((vals[i] / tot) * 100) + "%" : ""}`, "start")}`).join("");
      return `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(fill(T.chartOf, { n: 1 }))}" class="dt-svg">${g}</svg>`;
    }
    const all = d.cols.flatMap((c) => c.vals.filter((v) => v != null)), lo = Math.min(0, ...all), top = nice(Math.max(...all, 1)), span = (top - lo) || 1;
    const iw = W - M.l - M.r, ih = H - M.t - M.b, y = (v) => M.t + ih - ((v - lo) / span) * ih, n = d.labels.length;
    for (let k = 0; k <= 4; k++) { const v = lo + (span * k) / 4; g += `<line x1="${M.l}" x2="${W - M.r}" y1="${y(v)}" y2="${y(v)}" stroke="currentColor" opacity=".12"/>${text(M.l - 6, y(v) + 4, Math.round(v * 100) / 100, "end", 11)}`; }
    const step = iw / n;
    if (kind === "bars") {
      const bw = Math.min(40, (step * 0.8) / d.cols.length);
      d.cols.forEach((c, j) => c.vals.forEach((v, i) => { if (v == null) return; const x = M.l + step * i + (step - bw * d.cols.length) / 2 + bw * j, y0 = y(Math.max(v, 0)), y1 = y(Math.min(v, 0)); g += `<rect x="${x}" y="${y0}" width="${bw - 1}" height="${Math.max(1, y1 - y0)}" rx="2" fill="${PAL[j % PAL.length]}"><title>${esc(`${d.labels[i]}, ${c.name}: ${v}`)}</title></rect>`; }));
    } else {
      d.cols.forEach((c, j) => { const pts = c.vals.map((v, i) => (v == null ? null : [M.l + step * i + step / 2, y(v)])).filter(Boolean); g += `<polyline fill="none" stroke="${PAL[j % PAL.length]}" stroke-width="2.5" stroke-linejoin="round" points="${pts.map((p) => p.join(",")).join(" ")}"/>` + pts.map((p) => `<circle cx="${p[0]}" cy="${p[1]}" r="3.5" fill="${PAL[j % PAL.length]}"/>`).join(""); });
    }
    const every = Math.ceil(n / 12);
    g += d.labels.map((l, i) => (i % every ? "" : text(M.l + step * i + step / 2, H - M.b + 18, l.length > 10 ? l.slice(0, 9) + "…" : l))).join("");
    if (d.cols.length > 1) g += d.cols.map((c, j) => `<rect x="${M.l + j * 110}" y="${H - 16}" width="12" height="12" rx="2" fill="${PAL[j % PAL.length]}"/>${text(M.l + j * 110 + 18, H - 5, c.name.slice(0, 12), "start")}`).join("");
    return `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(fill(T.chartOf, { n: d.cols.length }))}" class="dt-svg">${g}</svg>${legend}`;
  }

  // The picture: the SVG, drawn on a white canvas at twice its size, saved as a PNG.
  function png(svgEl, name) {
    const s = new XMLSerializer().serializeToString(svgEl).replace("<svg ", `<svg xmlns="http://www.w3.org/2000/svg" color="#1d1d1b" font-family="Inter, Arial, sans-serif" width="${W}" height="${H}" `);
    const img = new Image();
    img.onload = () => {
      const c = document.createElement("canvas"); c.width = W * 2; c.height = H * 2;
      const x = c.getContext("2d"); x.fillStyle = "#ffffff"; x.fillRect(0, 0, c.width, c.height); x.drawImage(img, 0, 0, c.width, c.height);
      c.toBlob((b) => { const a = document.createElement("a"); a.href = URL.createObjectURL(b); a.download = name; document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 10000); }, "image/png");
    };
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(s.replace(/var\(--bg-1,#fff\)/g, "#ffffff"));
  }

  let open = new Set(); // sheets whose chart is showing (per page load)
  function panel() {
    const id = MB.sheets?.id?.(); const host = $("sx-tools"); if (!id || !host) return;
    let btn = host.querySelector("[data-dt=toggle]");
    if (!btn) { btn = document.createElement("button"); btn.type = "button"; btn.className = "k-ibtn ed-b"; btn.dataset.dt = "toggle"; btn.innerHTML = MB.ed?.icon("chart") || ""; host.querySelector(".sx-grow")?.before(btn); if (!btn.isConnected) host.append(btn); }
    const on = open.has(id); { const nm = MB.t(on ? T.hide : T.chart); btn.title = nm; btn.setAttribute("aria-label", nm); btn.dataset.tip = nm; } btn.setAttribute("aria-pressed", String(on));
    let box = $("dt-box");
    if (!on) { box?.remove(); return; }
    if (!box) { box = document.createElement("div"); box.id = "dt-box"; box.className = "dt-box"; host.insertAdjacentElement("afterend", box); }
    const d = series(MB.sheets.rows()), kind = mem(id)?.kind || "bars";
    box.innerHTML = d ? `<div class="dt-bar" role="group">${["bars", "lines", "pie"].map((k) => `<button type="button" class="k-btn${k === kind ? " primary" : ""}" data-dt="${k}" aria-pressed="${k === kind}">${esc(MB.t(T[k]))}</button>`).join("")}<span class="dt-grow"></span><button type="button" class="k-btn" data-dt="png">${esc(MB.t(T.picture))}</button></div>${draw(d, kind)}` : `<p class="mb-sub">${esc(MB.t(T.noNumbers))}</p>`;
  }
  MB.on("sheetTools", () => panel());
  document.addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-dt]"); if (!b) return;
    const id = MB.sheets?.id?.(); if (!id) return;
    const k = b.dataset.dt;
    if (k === "toggle") { open.has(id) ? open.delete(id) : open.add(id); panel(); }
    else if (k === "png") { const s = document.querySelector("#dt-box .dt-svg"); if (s) png(s, `${(document.querySelector(".rv-title, h1")?.textContent || "chart").trim().replace(/[^\w-]+/g, "-").slice(0, 40) || "chart"}.png`); }
    else { mem(id, { kind: k }); panel(); }
  });
  MB.data = { series, draw };
})();
