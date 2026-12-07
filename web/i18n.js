// Language: English or Spanish (Mexico). Loaded first, before app.js.
//
// How it works: every screen is written in English. When the language is Spanish, this file looks the English text up in the
// dictionary (i18n/es.js, a map from the English text to the Spanish text) and swaps it, in the page and in every new piece of
// the page, as soon as it appears. Text with a changing part uses {0}, {1}... for that part, for example "{0} Bots working".
// A text with no entry stays in English (`node scripts/i18n-extract.js --check` (run first by scripts/e2e.sh) fails the build on that, so it can't ship by accident).
//
// Which language: the choice kept on this device (Settings > General > Language): English, Español, or Automatic (follows the browser).
// With no choice kept, the app is English: an install that already exists never changes language by itself after an update.
// In English this file does nothing to the page: it does not walk it, watch it, or wrap the browser dialogs.
// Anything that must never be translated (what you or a Bot wrote, file contents, names) sits in an element with translate="no",
// or matches SKIP below.
(function () {
  const KEY = "mb-lang"; // "en" | "es" | "auto" (follow the browser) | missing = English, nothing chosen yet
  const store = {
    get() { try { return localStorage.getItem(KEY); } catch { return null; } },
    set(v) { try { if (v) localStorage.setItem(KEY, v); else localStorage.removeItem(KEY); } catch { /* private mode: no memory */ } },
  };
  const browserLang = () => {
    let list = [];
    try { list = navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language]; } catch { /* keep empty */ }
    for (const l of list) { const s = String(l || "").toLowerCase(); if (s.startsWith("es")) return "es"; if (s.startsWith("en")) return "en"; }
    return "en";
  };
  const pick = () => { const p = store.get(); return p === "es" || p === "en" ? p : p === "auto" ? browserLang() : "en"; };
  let cur = pick();
  if (cur === "es") document.documentElement.lang = "es-MX"; // English leaves the page exactly as it was written

  // ---- the dictionary
  const exact = new Map();
  const byKey = new Map(); // the Spanish of a text with holes, by its English key, for t()
  const patterns = []; // [regex, spanish template, number of holes]
  const norm = (s) => String(s).replace(/\s+/g, " ").trim();
  const holeSrc = "\\{(\\d+)\\}";
  const hole = { test: (k) => new RegExp(holeSrc).test(k) };
  const holeG = () => new RegExp(holeSrc, "g");
  function add(map) {
    for (const [en, es] of Object.entries(map)) {
      const k = norm(en);
      if (!k || typeof es !== "string") continue;
      if (!hole.test(k)) { exact.set(k, es); continue; }
      byKey.set(k, es);
      const lit = k.split(holeG()).filter((x, i) => i % 2 === 0).sort((a, b) => b.length - a.length)[0] || "";
      // A text with only a short lowercase word around its holes ("{0} of {1}") is too general: it only matches numbers, never a name or a title.
      const general = (lit.trim().length < 4 && !/^[A-Z]/.test(lit.trim())) || /^\{\d+\}.* ago$/.test(k); // "{0} min ago" holds a number, never "Changed 5"
      // A count or size at the very start ("{0} need you", "{0}% free", "{0} · Open") holds a number, never a title somebody typed.
      const counted = /^\{0\}(% free| needs? you| working| · (Open|Preview|Download( to open)?))( above| below)?$/.test(k);
      const hp = general ? "(\\d[\\d.,:%]*)" : counted ? "(\\d[^]*?)" : "([^]*?)";
      let re = "", last = 0, m;
      const order = []; // the number of each hole, in the order the holes appear in the English
      const hg = holeG();
      while ((m = hg.exec(k))) { re += k.slice(last, m.index).replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + hp; last = m.index + m[0].length; order.push(+m[1]); }
      re += k.slice(last).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      patterns.push({ re: new RegExp("^" + re + "$"), es, k, order, lit: lit.trim() });
    }
    cache.clear();
  }
  // Longer fixed text first, so "Delete {0} files" wins over "Delete {0}".
  const fixedLen = (p) => p.k.replace(/\{\d+\}/g, "").length;
  const sortPatterns = () => patterns.sort((a, b) => fixedLen(b) - fixedLen(a) || b.lit.length - a.lit.length);
  const cache = new Map();

  const MAXKEY = 240; // text with changing parts is matched only up to this length (longer is a paragraph somebody wrote); fixed text is looked up at any length
  const UNITS = new Set(["memory", "memories", "file", "files", "Bot", "Bots", "message", "messages", "day", "days", "hour", "hours", "minute", "minutes"]);
  const intact = (part) => part; // a name or a word somebody chose stays as it is
  // Holes that hold one of OUR sentences (an approval line): inside them any pattern may translate the sentence.
  // Everywhere else a hole keeps what somebody typed ("Started: Newsletter draft" stays as it is).
  const SENTENCE_HOLES = new Set(["Asked: {0}", "You approved: {0}", "You denied: {0}", "Expired, not done: {0}", "Blocked: {0}", "Allowed by your OK: {0}", "Allowed by rule: {0}", "You approved all like this for this task: {0}", "You approved all like this for 30 min: {0}", "Use the laptop: {0}", "Laptop: {0}"]);
  // Setting level names: translated only inside the sentences that name a level, so a routine called "Check in" stays as written.
  const DIAL_HOLES = new Set(["Dial set to {0}", "{0} wants On its own for {1} to be {2} instead of {3}.", "On its own for {0} is now {1} (was {2})"]);
  // The network-wall refusal names the level in its first hole ("None" or "Limited"): translated there only.
  const NET_WALL = "This project's Network access is {0}, and this server cannot build the wall that makes it real ({1}). The terminal was not started, so nothing ran with open network. Set Network access to Full, or ask whoever runs the server to allow user namespaces.";
  const NET_LEVELS = { None: "Ninguno", Limited: "Limitado" };
  const LEVELS = { "Only when I ask": "Solo cuando le pido", Suggest: "Sugerir", "Check in": "Avisar", "Act first": "Actuar primero" };
  // The text that fills a hole: translated only when it is words of ours (a sentence, or a plain unit), never a lone name.
  // mode: "sentence" (holds one of our sentences), "dial" (holds a level name), or nothing (anything else).
  function fill(part, mode) {
    if (part == null || part === "") return "";
    if (part.length > 400) return part;
    if (mode === "dial" && LEVELS[part.trim()]) return LEVELS[part.trim()];
    // Only text we have an exact entry for (a sentence of ours, a plain unit): a title or a name somebody wrote stays as it is.
    const es = exact.get(norm(part));
    if (es !== undefined && (/\s/.test(part.trim()) || UNITS.has(part))) return es;
    // A sentence of ours with changing parts of its own ("Start a Huddle: {0}") is translated from its shape.
    if (mode === "sentence" && /\s/.test(part.trim()) && part.length <= MAXKEY && !/^[a-z]/.test(part.trim())) { const viaPattern = patternFor(norm(part)); if (viaPattern !== undefined) return viaPattern; }
    return intact(part);
  }
  function patternFor(key) {
    // A line that starts with one of our own lead-ins ("You denied: ...") is read from that lead-in first: a longer entry that begins with a hole would otherwise swallow the lead-in.
    for (const p of patterns) {
      if (!SENTENCE_HOLES.has(p.k) || !key.startsWith(p.k.slice(0, p.k.indexOf("{")))) continue;
      const m = p.re.exec(key);
      if (m) return p.es.replace(holeG(), (_, n) => { const at = p.order.indexOf(+n); return at < 0 ? "" : fill(m[at + 1], "sentence"); });
    }
    for (const p of patterns) {
      if (p.lit && !key.includes(p.lit)) continue;
      if (key.length > MAXKEY && p.lit.length < 40) continue; // a long text is matched only by a pattern with a long fixed piece: cheap and exact
      const m = p.re.exec(key);
      if (m) {
        const mode = SENTENCE_HOLES.has(p.k) ? "sentence" : DIAL_HOLES.has(p.k) ? "dial" : "";
        return p.es.replace(holeG(), (_, n) => {
          const at = p.order.indexOf(+n);
          if (at < 0) return "";
          const before = p.k[p.k.indexOf("{" + n + "}") - 1]; // a name in quotes stays as written
          if (p.k === NET_WALL && +n === 0 && NET_LEVELS[m[at + 1]]) return NET_LEVELS[m[at + 1]];
          return before === '"' || before === "\u201c" ? m[at + 1] : fill(m[at + 1], mode);
        });
      }
    }
    return undefined;
  }
  // Names of the Bots: never translated, whatever they are called.
  function botName(v) {
    try { return typeof MB !== "undefined" && MB.bots && MB.bots().some((b) => b.name === v); } catch { return false; }
  }
  function tr(text) {
    if (cur !== "es" || text == null) return text;
    const raw = String(text);
    const key = norm(raw);
    if (!key || key.length > 2000 || !/[A-Za-zÁÉÍÓÚáéíóúñÑ]/.test(key)) return raw;
    let out = cache.get(key);
    if (out === undefined) {
      out = exact.get(key);
      if (out === undefined && key.length <= 1200) out = patternFor(key);
      if (out === undefined) {
        // Text put together from sentences: translated only when every sentence has an entry.
        const parts = key.split(/(?<=[.!?])\s+/);
        if (parts.length > 1) {
          const done = parts.map((p) => exact.get(p) ?? patternFor(p));
          if (done.every((x) => x !== undefined)) out = done.join(" ");
        }
      }
      if (out === undefined) out = null;
      if (cache.size > 8000) cache.clear();
      cache.set(key, out);
    }
    if (out === null) return raw;
    const lead = /^\s*/.exec(raw)[0], trail = /\s*$/.exec(raw)[0];
    return lead + out + trail;
  }
  // t("Bots working: {0}", n) for text built in code; the same dictionary, with the holes filled after (exact entries only).
  function t(en, ...vals) {
    const filled = (s) => s.replace(holeG(), (_, i) => (vals[+i] ?? ""));
    if (cur !== "es") return filled(en);
    const k = norm(en), es = exact.get(k) ?? byKey.get(k);
    return filled(es !== undefined ? es : en);
  }

  // ---- the page
  // What is never translated: what you or a Bot wrote (chat messages, memories, Docs, file names), code, inputs.
  const SKIP = [
    "script", "style", "textarea", "input", "select[multiple]", "code", "pre", "kbd", "svg", "canvas", "noscript", "[contenteditable=true]", "[contenteditable='']",
    "[translate=no]", ".notranslate",
    ".msg-row .bubble:not(.question):not(.working-bubble)", "#rv-doc", ".rv-doc", ".mem-text", ".mbf-name", ".ln-peek", ".hd-line", ".hd-answer", ".rv-title", ".rv-card-title", ".rv-note-text", ".rt-title", ".tg-rname", ".jb-ctext",
    // what a Bot asked, and its choices: the Bot's words (an approval is ours and is translated)
    ".bubble.ask:not(.approval) h4", ".bubble.ask:not(.approval) .o-text",
    // code and tables that somebody wrote
    ".xterm", ".cm-editor", ".md-table",
  ].join(",");
  const ATTRS = ["placeholder", "title", "aria-label", "alt", "aria-description"];
  const skipped = (el) => !el || (el.closest && !!el.closest(SKIP));

  function text(node) {
    if (cur !== "es") return;
    const p = node.parentNode;
    if (!p || skipped(p.nodeType === 1 ? p : p.parentElement)) return;
    const v = node.nodeValue;
    if (botName(v.trim())) return;
    const out = tr(v);
    if (out !== v) node.nodeValue = out;
  }
  function attrs(el) {
    if (cur !== "es" || el.nodeType !== 1) return;
    const inField = el.tagName === "INPUT" || el.tagName === "TEXTAREA";
    if (!inField && skipped(el) && !(el.localName === "svg" && !skipped(el.parentElement))) return; // a face's own label sits on its svg
    for (const a of ATTRS) {
      if (!el.hasAttribute(a)) continue;
      const v = el.getAttribute(a);
      if (botName(v.trim())) continue;
      const out = tr(v);
      if (out !== v) el.setAttribute(a, out);
    }
    if (el.tagName === "INPUT" && /^(button|submit|reset)$/i.test(el.type || "")) { const v = el.value, out = tr(v); if (out !== v) el.value = out; }
  }
  const SKIP_TAGS = /^(SCRIPT|STYLE|SVG|CANVAS|CODE|PRE|NOSCRIPT|TEXTAREA)$/i;
  function walk(root) {
    if (cur !== "es" || !root) return;
    if (root.nodeType === 3) { text(root); return; }
    if (root.nodeType !== 1 && root.nodeType !== 11) return;
    if (root.nodeType === 1) { attrs(root); if (skipped(root) || SKIP_TAGS.test(root.tagName)) return; }
    const w = document.createTreeWalker(root, 1 | 4, {
      acceptNode: (n) => {
        if (n.nodeType === 3) return 1;
        attrs(n); // an input's placeholder, a button's title
        return SKIP_TAGS.test(n.tagName) || n.matches(SKIP) ? 2 : 1;
      },
    });
    let n;
    while ((n = w.nextNode())) if (n.nodeType === 3) text(n);
  }
  let obs = null, queued = new Set(), attrOnly = new Set(), timer = 0;
  const take = (recs) => {
    for (const r of recs) {
      if (r.type === "childList") r.addedNodes.forEach((n) => queued.add(n));
      else if (r.type === "characterData") queued.add(r.target);
      else attrOnly.add(r.target);
    }
  };
  function flush() {
    timer = 0;
    if (obs) take(obs.takeRecords()); // changes made since the callback ran are not lost
    const list = [...queued], at = [...attrOnly]; queued = new Set(); attrOnly = new Set();
    obs && obs.disconnect();
    for (const n of list) { if (n.isConnected || n.nodeType === 3) walk(n); }
    for (const n of at) { if (n.isConnected) attrs(n); }
    start();
  }
  function start() {
    if (!obs) return;
    obs.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS.concat(["value"]) });
  }
  function enable() {
    if (obs || cur !== "es") return;
    obs = new MutationObserver((recs) => {
      take(recs);
      // Right away (a microtask), so a new screen is never seen in English first.
      if (!timer) { timer = 1; queueMicrotask(flush); }
    });
    walk(document.documentElement);
    start();
  }

  // Browser dialogs speak the language too (never touched in English).
  for (const f of cur === "es" ? ["alert", "confirm", "prompt"] : []) {
    const orig = window[f];
    if (typeof orig !== "function") continue;
    window[f] = function (msg, ...rest) { return orig.call(window, tr(msg), ...rest); };
  }

  const api = {
    get lang() { return cur; },
    // "en", "es", "auto" (follows the browser), or "" when nothing was chosen (English).
    get pref() { const p = store.get(); return p === "en" || p === "es" || p === "auto" ? p : ""; },
    browser: browserLang,
    add, tr, t, walk,
    ready() { sortPatterns(); enable(); },
    // Saves the choice on this device and tells the server (so the Bots answer in it). The page reloads to draw everything again.
    set(v, { reload = true } = {}) {
      store.set(v === "es" || v === "en" || v === "auto" ? v : "");
      let done = false;
      const go = () => { if (!done && reload) { done = true; location.reload(); } };
      try { fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify({ ui_lang: pick() }) }).catch(() => {}).finally(go); } catch { go(); }
      setTimeout(go, 1500);
    },
    // Called once the app is up. The server learns the language when the owner chooses it (set), or from the first device that has a
    // choice kept when the server knows none yet. The implicit English (nothing chosen) is never written: the server keeps following
    // ui_lang only when somebody set it, and two devices don't fight over it.
    async sync() {
      if (!api.pref) return;
      try {
        const s = await (await fetch("/api/settings", { credentials: "same-origin" })).json();
        if (s && !s.ui_lang) await fetch("/api/settings", { method: "PUT", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify({ ui_lang: cur }) });
      } catch { /* the server may not be reachable yet */ }
    },
    // The date and number language for Intl calls.
    get locale() { return cur === "es" ? "es-MX" : "en-US"; },
  };
  window.MBI18N = api;
  if (document.documentElement.getAttribute("data-nosync") == null) setTimeout(() => api.sync(), 4000);
})();
