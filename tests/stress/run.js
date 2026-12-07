#!/usr/bin/env node
// UI stress test, Tier 1: fake Bots, busy state, layout checks in the page, screenshots.
// Usage: node tests/stress/run.js   Env: STRESS_PORT (3190), STRESS_OUT (output folder), STRESS_SIZES, STRESS_TEXT, STRESS_ONLY (regex on screen name)
const { chromium } = require("playwright");
const { spawn } = require("child_process");
const fs = require("fs"), os = require("os"), path = require("path");

const ROOT = path.resolve(__dirname, "..", "..");
const PORT = process.env.STRESS_PORT || "3190";
const BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.env.STRESS_OUT || path.join(os.tmpdir(), "stress-out");
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const ALL_SIZES = { p900: [900, 700], laptop: [1280, 633], phone: [390, 844], narrow: [320, 568], p759: [759, 900], p761: [761, 900], t1000: [1000, 700], wide: [1920, 1080] };
const THEME = process.env.STRESS_THEME || "light";
const HEAVY = !!process.env.STRESS_HEAVY;
const SIZES = (process.env.STRESS_SIZES || "laptop,phone").split(",");
const TEXTS = (process.env.STRESS_TEXT || "mockup,large,larger").split(",");
const ONLY = process.env.STRESS_ONLY ? new RegExp(process.env.STRESS_ONLY) : null;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
fs.mkdirSync(OUT + "/shots", { recursive: true });

async function api(method, p, body) {
  const res = await fetch(BASE + "/api" + p, { method, headers: { Authorization: AUTH, ...(body ? { "Content-Type": "application/json" } : {}) }, body: body ? JSON.stringify(body) : undefined });
  const t = await res.text(); let j = t; try { j = JSON.parse(t); } catch {}
  return { ok: res.ok, status: res.status, body: j };
}

// ---------------------------------------------------------------- server
let server, dataDir;
async function startServer() {
  dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "stress-data-"));
  for (const d of ["bin", "data", "workspace"]) fs.mkdirSync(path.join(dataDir, d));
  fs.symlinkSync(path.join(ROOT, "scripts/fake-claude"), path.join(dataDir, "bin/claude"));
  server = spawn(path.join(ROOT, "target/debug/botd"), [], {
    cwd: dataDir, stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, PATH: `${dataDir}/bin:${process.env.PATH}`, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", DATA_DIR: dataDir + "/data", WORKSPACE_DIR: dataDir + "/workspace",
      WEB_DIR: path.join(ROOT, "web"), STARTER_BOTS: path.join(ROOT, "deploy/starter-bots.json"), USER_NAME: "Rob", BOTD_DEV_BOT_TOKEN: "dev-bot-token-0123456789",
      RUN_TIMEOUT_MINUTES: "90", SPEECH_PYTHON: "python3", SPEECH_WORKER: path.join(ROOT, "scripts/fake-speech.py"), TZ: "America/Mexico_City" },
  });
  server.stderr.on("data", () => {}); server.stdout.on("data", () => {});
  for (let i = 0; i < 60; i++) { try { const r = await fetch(BASE + "/healthz"); if (r.ok) break; } catch {} await sleep(500); }
  await api("PUT", "/settings", { first_run_done: "1" });
}
function stopServer() { try { server && server.kill("SIGKILL"); } catch {} try { fs.rmSync(dataDir, { recursive: true, force: true }); } catch {} }

// ---------------------------------------------------------------- busy state
const notes = [];
async function seed() {
  let bots = (await api("GET", "/bots")).body;
  const colors = ["#2bb3d9", "#9a6b3f", "#d9534f", "#7b61ff", "#3fbf6f"];
  const names = ["Scout", "Muse", "Blip", "Do-it-all", "A Bot with a very long name that keeps going and going"];
  for (let i = 0; i < names.length; i++) if (!bots.find((b) => b.name === names[i])) await api("POST", "/bots", { name: names[i], color: colors[i] });
  bots = (await api("GET", "/bots")).body;
  const ids = bots.map((b) => b.id);
  const say = (b, text) => api("POST", `/bots/${b.id}/messages`, { text });
  // Several Bots working at once (a long !slow run), one waiting on approval, one failed, one at its limit.
  const work = bots.slice(0, 5);
  for (const b of work) await say(b, "!slow 3000\nPlease look into the venue quotes and write a long summary.");
  const rest = bots.slice(5);
  if (rest[0]) await say(rest[0], `!tool Bash ${JSON.stringify({ command: "git push origin demo-branch" })}`);
  if (rest[1]) await say(rest[1], "Compare the two quotes !fail");
  if (rest[2]) await say(rest[2], "Write the post !refuse");
  const mem = (n) => ids.slice(0, n);
  const mk = async (kind, name, n, extra = {}) => { const r = await api("POST", `/${kind}`, { name, lead: ids[0], members: mem(n), ...extra }); if (!r.ok) notes.push(`${kind} ${name}: ${r.status} ${JSON.stringify(r.body).slice(0, 100)}`); return r; };
  await mk("groups", "Launch crew", 3); await mk("groups", "Weekly sync with a very long group name here", 4); await mk("groups", "Research", 2);
  await mk("huddles", "Pricing question", 3); await mk("huddles", "Which venue should we pick for the December workshop", 4);
  await mk("rooms", "Workshop launch", 3, { goal: "Fill 40 seats for the Dec 4 workshop.", budgetUsd: 3 });
  await mk("rooms", "Webcam", 4, { goal: "Find the best webcam under 200 dollars and report with sources.", budgetUsd: 3 });
  // A few Huddle questions and group messages so the views have content.
  const hs = (await api("GET", "/huddles")).body; const hl = Array.isArray(hs) ? hs : hs.huddles || [];
  if (hl[0]) await api("POST", `/huddles/${hl[0].id}/ask`, { text: "Should we raise the price to 129 dollars?" });
  const gs = (await api("GET", "/groups")).body; const gl = Array.isArray(gs) ? gs : gs.groups || [];
  if (gl[0]) await api("POST", `/groups/${gl[0].id}/messages`, { text: "Let us plan the launch week together." });
  if (HEAVY) {
    for (let i = 0; i < 25; i++) await api("POST", "/bots", { name: `Extra Bot ${i + 1}`, color: colors[i % colors.length] });
    const all = (await api("GET", "/bots")).body.map((b) => b.id);
    for (let i = 0; i < 20; i++) await api("POST", "/groups", { name: `Group number ${i + 1} with a longer name`, lead: all[0], members: all.slice(0, 2 + (i % 5)) });
    for (let i = 0; i < 6; i++) await api("POST", "/huddles", { name: `Huddle ${i + 1}: should we do the thing in December or in January`, lead: all[0], members: all.slice(0, 3) });
    const longword = "Supercalifragilisticexpialidocious".repeat(8);
    const md = "Here is a table:\n\n| Venue | Price | Seats | Notes |\n|---|---|---|---|\n| Roma Norte studio with a very long name | 12000 | 40 | Near the metro, good light, parking nearby for ten cars |\n| Condesa terrace | 9000 | 30 | Outdoor |\n\n```\nconst veryLongLine = 'x'.repeat(300) + ' and some more text to force sideways scroll in a code block';\n```\n\n" + longword + "\n\nhttps://example.com/" + "a".repeat(200) + "\n\n" + "Esta es una frase larga en español para probar el ajuste de línea. ".repeat(12);
    await api("POST", `/bots/${all[1]}/messages`, { text: md });
    await api("POST", `/bots/${all[2]}/messages`, { text: md });
  }
  await sleep(4000);
  return { bots };
}

// ---------------------------------------------------------------- the checks, run inside the page
const PAGE_CHECKS = `(isPhone) => {
  const out = []; const vw = innerWidth, vh = innerHeight;
  const cs = (e) => getComputedStyle(e);
  const desc = (e) => { let s = e.tagName.toLowerCase(); if (e.id) s += "#" + e.id; const c = typeof e.className === "string" ? e.className.trim().split(/\\s+/).filter(Boolean).slice(0, 3).join(".") : ""; if (c) s += "." + c; return s; };
  const add = (check, el, detail) => out.push({ check, sel: desc(el), detail, text: (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 40) });
  const shown = (e) => { const r = e.getBoundingClientRect(); const s = cs(e); return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none" && s.opacity !== "0"; };
  // The rectangle of e that is actually visible (cut by clipping parents and the screen); null when nothing shows.
  const clipRect = (e) => {
    let r = e.getBoundingClientRect(); let l = Math.max(r.left, 0), t = Math.max(r.top, 0), rr = Math.min(r.right, vw), b = Math.min(r.bottom, vh);
    for (let p = e.parentElement; p && p !== document.documentElement; p = p.parentElement) {
      const s = cs(p); if (s.position === "fixed") break;
      if (/(hidden|auto|scroll|clip)/.test(s.overflowX + s.overflowY)) { const pr = p.getBoundingClientRect(); if (/(hidden|auto|scroll|clip)/.test(s.overflowX)) { l = Math.max(l, pr.left); rr = Math.min(rr, pr.right); } if (/(hidden|auto|scroll|clip)/.test(s.overflowY)) { t = Math.max(t, pr.top); b = Math.min(b, pr.bottom); } }
    }
    return rr > l && b > t ? { l, t, r: rr, b } : null;
  };
  const inView = (e) => { if (!shown(e)) return false; for (let p = e; p && p !== document.body; p = p.parentElement) { if (p.hidden || p.getAttribute("aria-hidden") === "true" && !p.matches("svg, svg *")) return false; } return !!clipRect(e); };
  // 1 sideways scroll of the whole page
  if (document.documentElement.scrollWidth > vw + 1) out.push({ check: "page-hscroll", sel: "html", detail: document.documentElement.scrollWidth + " > " + vw, text: "" });
  const all = [...document.querySelectorAll("body *")].filter((e) => !/^(script|style|path|circle|rect|g|use|defs|line|polyline|polygon|ellipse|svg)$/i.test(e.tagName) && !e.closest("svg"));
  // 2 boxes past the screen edge (not hidden by a clipping parent)
  for (const e of all) { if (!shown(e)) continue; const r = e.getBoundingClientRect(); if (r.width < 4 || r.height < 4) continue; if ((r.right > vw + 2 || r.left < -2) && clipRect(e) && !e.closest("[hidden]")) { const s = cs(e); if (s.position === "fixed" || s.position === "sticky" || true) { add("off-screen-x", e, Math.round(r.left) + ".." + Math.round(r.right) + " of " + vw); } } }
  // 3 controls too small
  const min = isPhone ? 40 : 32;
  for (const e of document.querySelectorAll("button, select, input:not([type=hidden]):not([type=checkbox]):not([type=radio]), textarea, [role=button], [role=tab]")) {
    if (!inView(e)) continue; const r = e.getBoundingClientRect(); if (r.height < min - 1 && !e.closest("p, li > span")) add("small-control", e, Math.round(r.width) + "x" + Math.round(r.height) + " < " + min);
  }
  // 4 text cut off (hidden overflow with no ellipsis) and cut height
  for (const e of all) {
    if (!inView(e)) continue; const s = cs(e); if (!e.childNodes.length) continue;
    const hasText = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim().length > 1); if (!hasText) continue;
    if (/(hidden|clip)/.test(s.overflowX) && e.scrollWidth > e.clientWidth + 2 && s.textOverflow !== "ellipsis" && !e.matches("textarea, input")) add("text-cut-x", e, e.scrollWidth + " > " + e.clientWidth);
    if (/(hidden|clip)/.test(s.overflowY) && e.scrollHeight > e.clientHeight + 2 && !/-webkit-box/.test(s.display) && !e.matches("textarea, input")) add("text-cut-y", e, e.scrollHeight + " > " + e.clientHeight);
  }
  // 5 nested scroll boxes
  const scrolls = (e) => { const s = cs(e); return (/(auto|scroll)/.test(s.overflowY) && e.scrollHeight > e.clientHeight + 2) || (/(auto|scroll)/.test(s.overflowX) && e.scrollWidth > e.clientWidth + 2); };
  for (const e of all) { if (!inView(e) || !scrolls(e)) continue; let p = e.parentElement; while (p && p !== document.body) { if (scrolls(p) && inView(p)) { add("nested-scroll", e, "inside " + desc(p)); break; } p = p.parentElement; } }
  // 6 working rings: the ring is a pseudo-element 6 px outside the face box
  for (const f of document.querySelectorAll(".fw.working, .working .fw, .fw[class*=working]")) {
    if (!inView(f)) continue; const r = f.getBoundingClientRect(); const ps = getComputedStyle(f, "::before"); let out = -parseFloat(ps.top); if (!isFinite(out) || ps.content === "none") out = (ps.content === "none") ? 0 : 6; out = Math.max(0, out); const ring = { l: r.left - out, t: r.top - out, r: r.right + out, b: r.bottom + out };
    const card = f.closest(".bot-row, .cell, .gc-row, .hd-row, .rm-row, .tile, [class*=tile], [class*=-card], li, button") || f.parentElement; if (!card) continue;
    const cr = card.getBoundingClientRect(); const s = cs(card);
    if (ring.l < cr.left - 0.5 || ring.t < cr.top - 0.5 || ring.r > cr.right + 0.5 || ring.b > cr.bottom + 0.5) add(/(hidden|clip)/.test(s.overflowX + s.overflowY) ? "ring-cut" : "ring-spill", f, "ring outside " + desc(card));
    for (const sib of card.parentElement ? [...card.parentElement.children] : []) { if (sib === card || !shown(sib)) continue; const o = sib.getBoundingClientRect(); const w = Math.min(ring.r, o.right) - Math.max(ring.l, o.left), h = Math.min(ring.b, o.bottom) - Math.max(ring.t, o.top); if (w > 1 && h > 1) add("ring-overlaps-neighbour", f, "over " + desc(sib)); }
  }
  // 7 list rows: same height for the same kind, and no row on top of the next
  for (const sel of ["#bot-list", "#hidden-list", "#gc-side", "#rm-side", "#hd-side", "#nav-main", "#nav-tools"]) {
    const box = document.querySelector(sel); if (!box || !inView(box)) continue;
    const rows = [...box.querySelectorAll(":scope > *")].filter(shown); if (rows.length < 2) continue;
    const hs = rows.map((r) => Math.round(r.getBoundingClientRect().height)); if (Math.max(...hs) - Math.min(...hs) > 2 && /bot-list|hidden-list/.test(sel)) add("row-height-varies", box, hs.join(","));
    for (let i = 0; i < rows.length - 1; i++) { const a = rows[i].getBoundingClientRect(), b = rows[i + 1].getBoundingClientRect(); if (Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && a.bottom - b.top > 2 && b.bottom > a.top) add("rows-overlap", rows[i], "with next, " + Math.round(a.bottom - b.top) + " px"); }
  }
  // 8 windows that do not fit the screen
  for (const w of document.querySelectorAll("[role=dialog], .modal, .mb-menu, .mb-sheet, .popover, [class*=modal] > *:not([hidden])")) {
    if (!inView(w)) continue; const r = w.getBoundingClientRect(); if (r.width < 40) continue; if (r.right > vw + 1 || r.left < -1 || r.bottom > vh + 1 || r.top < -1) add("window-off-screen", w, [r.left, r.top, r.right, r.bottom].map(Math.round).join(","));
  }
  return out;
}`;


// ---------------------------------------------------------------- contrast (WCAG), run in the page
const CONTRAST_CHECKS = `(isPhone) => {
  const out = []; const cs = (e) => getComputedStyle(e);
  const cv = document.createElement("canvas"); cv.width = cv.height = 1; const cx = cv.getContext("2d", { willReadFrequently: true });
  const parse = (c) => { if (!c || c === "transparent") return null; try { cx.clearRect(0, 0, 1, 1); cx.fillStyle = "#000"; cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const d = cx.getImageData(0, 0, 1, 1).data; if (d[3] === 0) return null; /* premultiplied rounding: undo */ return { r: d[0], g: d[1], b: d[2], a: d[3] / 255 }; } catch { return null; } };
  try { for (const a of document.getAnimations()) { try { a.finish(); } catch {} } } catch {}
  const over = (f, b) => ({ r: f.r * f.a + b.r * (1 - f.a), g: f.g * f.a + b.g * (1 - f.a), b: f.b * f.a + b.b * (1 - f.a), a: 1 });
  const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b); };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const desc = (e) => { let s = e.tagName.toLowerCase(); if (e.id) s += "#" + e.id; const c = typeof e.className === "string" ? e.className.baseVal === undefined ? e.className.trim().split(/\\s+/).filter(Boolean).slice(0, 3).join(".") : "" : (e.className.baseVal || "").split(" ").slice(0, 3).join("."); if (c) s += "." + c; return s; };
  const page = parse(cs(document.body).backgroundColor); const pageBg = page && page.a > 0 ? page : { r: 255, g: 255, b: 255, a: 1 };
  // Background behind an element: stack the ancestors' background colours. Returns { c, image } (image = a picture or gradient is in the way).
  const bgOf = (e) => { const layers = []; let image = false; for (let p = e; p; p = p.parentElement) { const s = cs(p); if (s.backgroundImage && s.backgroundImage !== "none" && p !== e) image = true; const c = parse(s.backgroundColor); if (c && c.a > 0) { layers.push(c); if (c.a >= 1) break; } } let base = pageBg; for (let i = layers.length - 1; i >= 0; i--) base = over(layers[i], base); return { c: base, image }; };
  const opac = (e) => { let o = 1; for (let p = e; p; p = p.parentElement) o *= parseFloat(cs(p).opacity); return o; };
  const visible = (e) => { const r = e.getBoundingClientRect(); const s = cs(e); return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none" && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth && !e.closest("[hidden]"); };
  const add = (check, e, detail, text) => out.push({ check, sel: desc(e), detail, text: (text || e.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 40) });
  // 1 text on its background
  for (const e of document.querySelectorAll("body *")) {
    if (e.closest("svg") && e.tagName.toLowerCase() !== "text") continue;
    if (!visible(e) || /^(script|style)$/i.test(e.tagName)) continue;
    const own = [...e.childNodes].filter((n) => n.nodeType === 3 && n.textContent.trim().length > 0); if (!own.length && !(e.matches("input, textarea") && (e.value || e.placeholder))) continue;
    const s = cs(e); if (e.disabled) continue;
    let fg = parse(s.color); if (!fg) continue; const o = opac(e); const bg = bgOf(e); fg = over({ ...fg, a: fg.a * o }, bg.c);
    const size = parseFloat(s.fontSize), bold = parseInt(s.fontWeight) >= 700; const large = size >= 24 || (size >= 18.66 && bold); const need = large ? 3 : 4.5;
    const r = ratio(fg, bg.c); if (r < need) add(bg.image ? "low-contrast-over-image" : "low-contrast-text", e, r.toFixed(2) + " < " + need + " (" + size + "px)");
  }
  // 2 icons (svg strokes) need 3:1
  for (const e of document.querySelectorAll("svg.i, svg.icon, button svg")) { if (!visible(e) || e.matches(".face, .face *")) continue; const s = cs(e); const c = parse(s.stroke && s.stroke !== "none" ? s.stroke : s.color); if (!c) continue; const bg = bgOf(e); const r = ratio(over({ ...c, a: c.a * opac(e) }, bg.c), bg.c); if (r < 3) add("low-contrast-icon", e, r.toFixed(2) + " < 3"); }
  // 3 Bot face effect marks (z, dots, spark, waves, scribble): drawn outside the tile, on the card
  for (const g of document.querySelectorAll("svg.face g.f-z, svg.face g.f-dots, svg.face g.f-spark, svg.face g.f-waves, svg.face g.f-scribble, svg.face g.f-drop, svg.face g.f-rays")) {
    if (!visible(g)) continue; const shape = g.querySelector("text, path, circle"); if (!shape) continue; const s = cs(shape); const raw = s.fill !== "none" && s.fill !== "rgba(0, 0, 0, 0)" ? s.fill : s.stroke; const c = parse(raw); if (!c) continue;
    const bg = bgOf(g.ownerSVGElement.parentElement || g.ownerSVGElement); const r = ratio(over({ ...c, a: c.a * opac(g) }, bg.c), bg.c);
    if (r < 3) add("face-mark-invisible", g, r.toFixed(2) + " < 3 (" + raw + " on rgb(" + [bg.c.r, bg.c.g, bg.c.b].map(Math.round) + "))", g.getAttribute("class"));
  }
  // 4 words that sit on top of a Bot face or picture with no box behind them
  const faces = [...document.querySelectorAll("svg.face, img.avatar, .poster")].filter(visible).map((f) => ({ f, r: f.getBoundingClientRect() }));
  for (const e of document.querySelectorAll("body *")) {
    if (!visible(e) || e.closest("svg")) continue; const own = [...e.childNodes].filter((n) => n.nodeType === 3 && n.textContent.trim().length > 0); if (!own.length) continue;
    const tr = e.getBoundingClientRect(); const sBg = parse(cs(e).backgroundColor); if (sBg && sBg.a > 0.5) continue;
    for (const { f, r } of faces) { if (f === e || f.contains(e) || e.contains(f)) continue; const w = Math.min(tr.right, r.right) - Math.max(tr.left, r.left), h = Math.min(tr.bottom, r.bottom) - Math.max(tr.top, r.top); if (w > 3 && h > 3 && w * h > 0.15 * tr.width * tr.height) { add("text-over-face", e, "overlaps " + desc(f)); break; } }
  }
  return out;
}`;

// ---------------------------------------------------------------- screens (each one opens fresh)
function screens(boots, rooms) {
  const S = [];
  S.push(["today", async (p) => { await p.evaluate(() => { location.hash = ""; }); await p.evaluate(() => { const t = document.querySelector("#nav-main a, #nav-main button"); t && t.click(); }); }]);
  for (const id of rooms.views) S.push([`view-${id}`, async (p) => { await p.evaluate((v) => { location.hash = "view=" + v; }, id); }]);
  boots.forEach((b, i) => S.push([`chat-${i}-${b.name.slice(0, 10).replace(/\W+/g, "")}`, async (p) => { await p.evaluate((id) => MB.openBot(id), b.id); await p.waitForSelector("#input", { state: "visible", timeout: 8000 }).catch(() => {}); }]));
  for (const [side, n] of [["gc-side", rooms.gc], ["hd-side", rooms.hd], ["rm-side", rooms.rm]]) {
    for (let i = 0; i < n; i++) S.push([`${side}-${i}`, async (p) => { await openRow(p, side, i); }]);
  }
  const click = (name, sel) => S.push([name, async (p) => { await p.locator(sel).first().click({ timeout: 4000 }); }]);
  click("search", "#search-btn"); click("new-bot", "#new-btn");
  S.push(["chat-more-menu", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[0].id); await p.locator("#chat-more").click({ timeout: 4000 }); }]);
  S.push(["model-picker", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[0].id); await p.locator("#model-chip").click({ timeout: 4000 }); }]);
  S.push(["about-bot", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[0].id); await p.locator("#bot-pill").click({ timeout: 4000 }); }]);
  S.push(["bot-screen", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[0].id); await p.locator("#screen-btn").click({ timeout: 4000 }); }]);
  S.push(["composer-long", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[0].id); await p.waitForSelector("#input", { state: "visible" }); await p.fill("#input", ("Mensaje largo con emoji 😀🎉 y palabra " + "Supercalifragilisticexpialidocious".repeat(6) + " ").repeat(6)); }]);
  S.push(["chat-md-1", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[1].id); await sleep(800); }]);
  S.push(["chat-md-2", async (p) => { await p.evaluate((id) => MB.openBot(id), boots[2].id); await sleep(800); }]);
  S.push(["bots-page-phone", async (p) => { await p.locator('#tabbar [data-tab]').nth(1).click({ timeout: 3000 }); }]);
  S.push(["faces-all-states", async (p) => { await p.evaluate(() => { const bg = getComputedStyle(document.body).backgroundColor; const box = document.createElement("div"); box.id = "stress-faces"; box.style.cssText = "position:fixed;left:8px;top:8px;z-index:99999;display:grid;grid-template-columns:repeat(5,64px);gap:14px;padding:12px;background:" + bg; for (const st of Object.keys(Faces.STATES)) { const w = document.createElement("div"); w.className = "fw " + st; w.title = st; w.innerHTML = Faces.svg(Faces.SHAPES[0] && (Faces.SHAPES[0].id || Faces.SHAPES[0]), "#4f8cff", 56, { state: st }); box.appendChild(w); } document.body.appendChild(box); }); }]);
  S.push(["settings", async (p) => { await p.evaluate(() => { location.hash = "view=settings"; }); }]);
  return ONLY ? S.filter(([n]) => ONLY.test(n)) : S;
}
// Opens the n-th row of a side list. On a phone the lists live on the Bots page; open it first when the list is hidden.
async function openRow(p, side, n) {
  const sel = `#${side} button, #${side} a, #${side} [role=button], #${side} [data-id]`;
  let rows = p.locator(sel); if (!(await rows.count())) { await p.locator("#tabbar [data-tab]").nth(1).click({ timeout: 2000 }).catch(() => {}); await sleep(500); rows = p.locator(sel); }
  const c = await rows.count(); if (!c) throw new Error("no rows in " + side);
  await rows.nth(Math.min(n, c - 1)).click({ timeout: 4000 });
}

// ---------------------------------------------------------------- run
(async () => {
  await startServer();
  process.on("exit", stopServer); process.on("SIGINT", () => { stopServer(); process.exit(1); });
  const { bots } = await seed();
  const browser = await chromium.launch();
  // Count the side lists and the views once.
  const probe = await (await browser.newContext({ viewport: { width: 1280, height: 900 }, extraHTTPHeaders: { Authorization: AUTH } })).newPage();
  await probe.addInitScript(() => localStorage.setItem("mb.lastSeen", String(Date.now())));
  await probe.goto(BASE + "/"); await probe.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 20000 }); await sleep(1500);
  const rooms = await probe.evaluate(() => {
    const n = (id) => document.querySelectorAll(`#${id} button, #${id} a, #${id} [role=button], #${id} [data-id]`).length;
    return { views: MB._views.map((v) => v.id), gc: Math.min(n("gc-side"), 3), hd: Math.min(n("hd-side"), 2), rm: Math.min(n("rm-side"), 2) };
  });
  const sideText = await probe.evaluate(() => ["gc-side", "hd-side", "rm-side"].map((id) => [id, (document.getElementById(id)?.innerText || "").slice(0, 80)]));
  console.log("views:", rooms.views.join(","), "rows:", rooms.gc, rooms.hd, rooms.rm, JSON.stringify(sideText), "seed notes:", notes);
  await probe.context().close();
  const list = screens(bots, rooms);
  const findings = new Map(); const shotsIndex = []; const errorsSeen = []; let n = 0;
  for (const size of SIZES) for (const text of TEXTS) {
    const [w, h] = ALL_SIZES[size]; const phone = size === "phone" || size === "narrow" || size === "p759";
    const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 1, isMobile: phone, hasTouch: phone, extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript(([t, th]) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", th); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, [text, THEME]);
    const page = await ctx.newPage(); page.setDefaultTimeout(8000);
    page.on("dialog", (d) => d.dismiss().catch(() => {}));
    let errs = [];
    page.on("console", (m) => { if (m.type() === "error" && !/favicon/.test(m.location().url || "")) errs.push("console: " + m.text().slice(0, 140)); });
    page.on("pageerror", (e) => errs.push("pageerror: " + e.message.slice(0, 140)));
    for (const [name, open] of list) {
      n++; const tag = `${name}__${size}__${text}`; errs = [];
      try {
        await page.goto(BASE + "/", { waitUntil: "load" });
        await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
        await sleep(700);
        await open(page); await sleep(900);
        let res = await page.evaluate(`(${PAGE_CHECKS})(${phone})`); if (process.env.STRESS_CONTRAST) res = res.concat(await page.evaluate(`(${CONTRAST_CHECKS})(${phone})`).catch((e) => [{ check: "contrast-failed", sel: "", detail: String(e.message).slice(0, 80), text: "" }]));
        const file = `shots/${tag}.png`; await page.screenshot({ path: path.join(OUT, file) }).catch(() => {});
        shotsIndex.push({ name, size, text, file });
        for (const f of res) { const key = [name, f.check, f.sel].join("|"); const e = findings.get(key) || { screen: name, check: f.check, sel: f.sel, detail: f.detail, text: f.text, combos: [] }; e.combos.push(`${size}/${text}`); findings.set(key, e); }
        for (const m of errs) errorsSeen.push({ tag, m });
      } catch (e) { findings.set(`${name}|open-failed|${size}${text}`, { screen: name, check: "open-failed", sel: "", detail: String(e.message).split("\n")[0], text: "", combos: [`${size}/${text}`] }); }
    }
    await ctx.close(); console.log(`done ${size}/${text} (${n} screens so far, ${findings.size} findings)`);
  }
  await browser.close();
  const arr = [...findings.values()];
  fs.writeFileSync(path.join(OUT, "findings.json"), JSON.stringify({ findings: arr, errors: errorsSeen, shots: shotsIndex, seedNotes: notes }, null, 1));
  console.log(`findings: ${arr.length}, console errors: ${errorsSeen.length}, shots: ${shotsIndex.length}, out: ${OUT}`);
  stopServer(); process.exit(0);
})().catch((e) => { console.error(e); stopServer(); process.exit(2); });
