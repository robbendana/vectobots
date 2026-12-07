#!/usr/bin/env node
// Finds every piece of English text a person can see in the web app, so each one can be translated.
//
//   node scripts/i18n-extract.js            # prints the list (JSON) of texts missing from web/i18n/es.js
//   node scripts/i18n-extract.js --all      # every text found
//   node scripts/i18n-extract.js --check    # exit 1 if any text has no Spanish (this is the "untranslated strings" check)
//
// It reads web/*.js, web/features/*.js, web/index.html and web/login.html with the TypeScript parser (any JavaScript is fine for it).
// Text with a changing part is written "{0}", "{1}" (the same form i18n.js looks up). Texts that are not for people go in
// scripts/i18n-ignore.json ("exact": [...], "regex": [...]).
"use strict";
const fs = require("fs"), path = require("path");
let ts;
for (const base of [undefined, "/opt/node22/lib/node_modules", "/usr/lib/node_modules", "/usr/local/lib/node_modules"]) {
  try { ts = require(base ? path.join(base, "typescript") : "typescript"); break; } catch { /* next */ }
}
if (!ts) { console.error("The TypeScript package is needed (npm i -g typescript)."); process.exit(2); }

const root = path.join(__dirname, "..");
const webDir = path.join(root, "web");
const args = process.argv.slice(2);

const ignore = (() => { try { return JSON.parse(fs.readFileSync(path.join(__dirname, "i18n-ignore.json"), "utf8")); } catch { return { exact: [], regex: [] }; } })();
const ignoreExact = new Set(ignore.exact || []);
const ignoreRe = (ignore.regex || []).map((r) => new RegExp(r));

const ENT = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", middot: "·", hellip: "…", mdash: "—", ndash: "–", times: "×", rarr: "→", larr: "←", bull: "•", copy: "©", laquo: "«", raquo: "»", check: "✓" };
const decode = (s) => s.replace(/&(#x?[0-9a-f]+|[a-z]+);/gi, (m, e) => {
  if (e[0] === "#") { const n = e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10); return Number.isFinite(n) ? String.fromCodePoint(n) : m; }
  return ENT[e.toLowerCase()] ?? m;
});
const norm = (s) => s.replace(/\s+/g, " ").trim();
// Holes are numbered from {0} in the order they appear in each text: "Delete {3}" and "Delete {7}" are one text, "Delete {0}".
function canon(k, v) {
  const map = {}; let n = 0;
  const nk = k.replace(/\{(\d+)\}/g, (_, d) => { if (!(d in map)) map[d] = n++; return `{${map[d]}}`; });
  const nv = v === undefined ? undefined : v.replace(/\{(\d+)\}/g, (m, d) => (d in map ? `{${map[d]}}` : m));
  return [nk, nv];
}

// Keys of objects and the names of calls whose string is meant for people.
const UI_KEYS = new Set(["title", "sub", "label", "hint", "text", "desc", "description", "placeholder", "tip", "msg", "message", "empty", "heading", "summary", "caption", "cta", "button", "btn", "name", "note", "help", "lead", "body", "subtitle", "tooltip", "aria", "ariaLabel", "confirm", "yes", "no", "ok", "cancel", "error", "err", "success", "toast", "detail", "line", "headline", "intro", "blurb", "words", "chip"]);
const UI_CALLS = /(^|\.)(toast|alert|confirm|prompt|notify|flash|say|announce|problem|loading|emptyState|empty|banner|setStatus|status)$/;
const UI_PROPS = new Set(["textContent", "innerText", "placeholder", "title", "ariaLabel", "alt", "label", "value"]);
const UI_ATTR = /^(placeholder|title|aria-label|alt|aria-description|data-tip|data-label|data-empty)$/;

const STOP = /(^|\s)(the|a|an|to|of|in|on|for|with|your|you|is|are|not|no|at|by|from|and|or|ago|left|more|just|now|yet|new|this|that|it|its|has|have|been|wants|needs|needs|than|over|under|before|after)(\s|$)/i;
function hasWords(s) { const r = s.replace(/\{\d+\}/g, " "); return /[A-Za-z]{3,}/.test(r) || (/\{\d+\}/.test(s) && /(^|\s)(of|at|in|on|to|by|or|ago|new)(\s|$)/.test(r)); }
function codeish(s) {
  if (/^[a-z]+([A-Z][a-z0-9]*)+$/.test(s) || /^[a-z0-9]+(_[a-zA-Z0-9]+)+$/.test(s)) return true; // keys of a table
  if (/^(https?:|\/|\.\/|#|--|data:|[a-z0-9_.-]+\.(js|css|png|svg|json|html|md|csv|txt))/i.test(s)) return true;
  if (/^[a-z][a-zA-Z0-9_.:-]*$/.test(s) && !/^[A-Z]/.test(s)) return true; // identifiers, css classes, event names
  if (/[;{}]\s*$/.test(s.replace(/\{\d+\}\s*$/, "")) || /=>|\bfunction\b|\(\)|^\w+\(.*\)$|[a-z]\.[a-z]+\(/.test(s)) return true;
  if (/^[#.\[]?[\w-]+([ >+~,][#.\[]?[\w:()="'*^$-]+)*$/.test(s) && !/^[A-Z]/.test(s) && !(/\s/.test(s) && STOP.test(s))) return true; // css selectors (a lowercase phrase with an English small word is text)
  if (/^[\w-]+(\s[\w-]+)*$/.test(s) && !/^[A-Z¿¡]/.test(s) && !/[A-Z]/.test(s.slice(1))) return s.split(" ").every((w) => /^[a-z0-9_-]+$/.test(w)) && s.split(" ").length < 4 && !STOP.test(s);
  return false;
}
function keep(s) {
  if (/[{;]\s*[a-z-]+\s*:[^;{]*[;}]/.test(s.replace(/\{\d+\}/g, ""))) return false; // CSS
  if (/^[#.][\w-]+/.test(s) && !/\s[A-Za-z]{4,}\s[A-Za-z]{4,}/.test(s)) return false; // selectors
  if (!hasWords(s)) return false;
  if (ignoreExact.has(s) || ignoreRe.some((r) => r.test(s))) return false;
  return true;
}

// Text between tags (and attributes that people see) in a piece of HTML. Holes are already "{n}".
function fromHtml(h, out) {
  // attributes
  h.replace(/\s(placeholder|title|aria-label|alt|aria-description|data-tip|data-label|data-empty)=(?:"([^"]*)"|'([^']*)')/g, (m, a, v1, v2) => { push(v1 ?? v2, out, true); return m; });
  // text between tags
  const stripped = h.replace(/<(script|style)[\s\S]*?<\/\1>/gi, " ").replace(/<!--[\s\S]*?-->/g, " ");
  for (const seg of stripped.split(/<[^>]*>/)) push(seg, out, true); // text between tags is text, whatever it looks like
}
function push(raw, out, force) {
  if (raw == null) return;
  let s = norm(decode(String(raw)));
  // A hole glued to a word ("${icon}Delete") is an element in the page: the text node is just "Delete".
  s = s.replace(/^(\{\d+\})+(?=[A-Za-z¿¡])/, "").replace(/(?<=[A-Za-z.!?…:])(\{\d+\})+$/, (m) => (/\{\d+\}$/.test(s) && /[A-Za-z.!?…:]\{\d+\}$/.test(s) && /\s/.test(s) ? m : m));
  s = canon(s)[0];
  if (!s || !keep(s) || /="|textarea\[/.test(s)) return; // pieces of markup are not text
  if (!/\s/.test(s) && /^[a-z]+([A-Z][a-z0-9]*|_[a-z0-9]+)+$/.test(s)) return; // the name of an entry in a module's own table, not a text
  if (!force && codeish(s)) return;
  out.add(s);
}

// A template/string literal as text: expressions become {0}, {1}, ...
function literalText(node) {
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return node.text;
  if (ts.isTemplateExpression(node)) {
    let n = 0, out = node.head.text;
    for (const sp of node.templateSpans) out += `{${n++}}` + sp.literal.text;
    return out;
  }
  return null;
}
// "a" + b + "c" -> "a{0}c"
function concatText(node) {
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const l = concatText(node.left), r = concatText(node.right);
    if (l === null && r === null) return null;
    return (l ?? "{#}") + (r ?? "{#}");
  }
  if (ts.isParenthesizedExpression(node)) return concatText(node.expression);
  return literalText(node);
}
function renumber(s) { let n = 0; return s.replace(/\{#\}|\{\d+\}/g, () => `{${n++}}`); }

function inTemplateHole(n) { for (let p = n.parent; p; p = p.parent) { if (ts.isTemplateSpan(p)) return true; if (ts.isStatement(p)) return false; } return false; }

function scan(file, out, srcText) {
  const src = srcText ?? fs.readFileSync(file, "utf8");
  const sf = ts.createSourceFile(file, src, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS);
  const keyName = (n) => (n && (ts.isIdentifier(n) || ts.isStringLiteral(n)) ? n.text : "");
  function visit(node) {
    if (node.kind === ts.SyntaxKind.JsxText) return;
    // A module that has its own English/Spanish tables (accounts.js) is already translated.
    if (ts.isPropertyAssignment(node) && /^(en|es)$/.test(keyName(node.name)) && ts.isObjectLiteralExpression(node.initializer)) return;
    const lit = ts.isTemplateExpression(node) || ts.isNoSubstitutionTemplateLiteral(node) || ts.isStringLiteral(node) ? literalText(node) : null;
    if (lit !== null) {
      const parent = node.parent;
      // Markup inside a string: take its text and the attributes people see.
      if (/<[a-z!/][^>]*>/i.test(lit) && /[>]\s*[^<\s]/.test(lit) || /\s(placeholder|title|aria-label|alt)=/.test(lit)) fromHtml(lit, out.set);
      else if (!/<[a-z/][^>]*>/i.test(lit)) {
        let sink = false;
        if (parent) {
          if (ts.isPropertyAssignment(parent) && parent.initializer === node && UI_KEYS.has(keyName(parent.name))) sink = true;
          else if (ts.isCallExpression(parent) && parent.arguments.includes(node)) {
            if (sink !== true) sink = "maybe";
            const fn = parent.expression, name = ts.isPropertyAccessExpression(fn) ? fn.getText(sf) : ts.isIdentifier(fn) ? fn.text : "";
            if (UI_CALLS.test(name) || /^(t|tr)$/.test(name.split(".").pop())) sink = /^(t|tr)$/.test(name) && /^[a-z][A-Za-z0-9_]*$/.test(lit) ? false : true; // t("pin") is a key into a module's own table, not a text
            if (/setAttribute$/.test(name) && parent.arguments[0] !== node && ts.isStringLiteral(parent.arguments[0]) && UI_ATTR.test(parent.arguments[0].text)) sink = true;
          } else if (ts.isBinaryExpression(parent) && parent.right === node && parent.operatorToken.kind === ts.SyntaxKind.EqualsToken && ts.isPropertyAccessExpression(parent.left) && UI_PROPS.has(parent.left.name.text)) sink = true;
          else if (ts.isNewExpression(parent) && /Error$/.test(parent.expression.getText(sf))) sink = true;
          else if (ts.isArrayLiteralExpression(parent)) sink = "maybe";
          else if (ts.isReturnStatement(parent) || ts.isConditionalExpression(parent) || ts.isBinaryExpression(parent) || ts.isArrowFunction(parent) || ts.isVariableDeclaration(parent)) sink = "maybe";
        }
        const s = norm(lit);
        if (sink === true) push(lit, out.set, true);
        else if (/^[A-Z¿¡"“(][^\n]*([A-Za-z0-9.!?…:)]|\{\d+\})$/.test(s) && /\s/.test(s) && !codeish(s) && !/[<>{}=;]/.test(s.replace(/\{\d+\}/g, ""))) push(lit, out.set);
        else if (sink === "maybe" && /^[A-Z][a-z]+[….]?$/.test(s)) push(lit, out.set);
        else if (parent && ts.isPropertyAssignment(parent) && parent.initializer === node && /^[A-Z][a-z]+( [a-z]+){0,3}[….]?$/.test(s)) push(lit, out.set); // a label in a table of words ({ steady: "Steady" })
        else if (ts.isPropertyAssignment(parent) && parent.initializer === node && /\{[a-zA-Z]+\}/.test(s) && /\s/.test(s) && /[A-Za-z]{3,}/.test(s.replace(/\{[a-zA-Z]+\}/g, " "))) out.set.add(s); // a table's text with named holes: "{bot} is changing this"
        else if ((STOP.test(s) || /^[a-z]{3,}( [a-z]+)* \{\d+\}$/.test(s)) && /\s/.test(s) && !/[<>=;]|\{[^0-9]|^\.|[a-z]-[a-z]/.test(s) && !codeish(s)) push(lit, out.set, true); // lowercase or hole-first text: "{0} min ago", "wants your OK"
      }
      if (ts.isTemplateExpression(node)) { for (const sp of node.templateSpans) visit(sp.expression); return; }
      return;
    }
    if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
      const c = concatText(node);
      if (c !== null && /[A-Za-z]{3,}/.test(c.replace(/\{#\}/g, ""))) {
        const s = renumber(c);
        if (/<[a-z/]/i.test(s)) fromHtml(s, out.set); else if (/^[A-Z¿¡]/.test(norm(s)) && /\s/.test(norm(s))) push(s, out.set);
        // The pieces of a concatenation are still visited, so a piece that is text on its own is also found.
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(sf);
}

function htmlFile(file, out) {
  let h = fs.readFileSync(file, "utf8");
  h = h.replace(/<script[\s\S]*?<\/script>/gi, " ").replace(/<style[\s\S]*?<\/style>/gi, " ");
  fromHtml(h, out.set);
  // inline scripts of the page are scanned as JS
  const raw = fs.readFileSync(file, "utf8");
  if (/login\.html$/.test(file)) return; // its own small table (see the script in the page)
  raw.replace(/<script>([\s\S]*?)<\/script>/gi, (m, js) => { scan(file + ".inline.js", out, js); return m; });
}

function files() {
  const out = [];
  for (const d of [webDir, path.join(webDir, "features")]) for (const f of fs.readdirSync(d)) if (f.endsWith(".js") && f !== "i18n.js") out.push(path.join(d, f));
  return out.filter((f) => !/[\\/]vendor[\\/]/.test(f));
}

// Messages the server sends that the app shows as they are (errors in bad("...") and the like). {name} and {} holes become {0}, {1}.
function rustTexts(out, where) {
  const dir = path.join(root, "server", "src");
  const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : e.name.endsWith(".rs") ? [path.join(d, e.name)] : []));
  const re = /\b(?:bad|bad_status|not_found|forbidden|conflict|unauthorized)\(\s*(?:format!\(\s*)?"((?:[^"\\]|\\.)*)"/g;
  for (const f of walk(dir)) {
    if (/_tests?\.rs$/.test(f)) continue;
    const src = fs.readFileSync(f, "utf8").replace(/#\[cfg\(test\)\]\s*mod \w+ \{[\s\S]*$/, "");
    let m;
    while ((m = re.exec(src))) {
      let t = m[1].replace(/\\"/g, '"').replace(/\\n/g, " ").replace(/\\'/g, "'").replace(/\\\\/g, "\\");
      let n = 0; t = t.replace(/\{[a-z_0-9.]*(?::[^}]*)?\}/gi, () => `{${n++}}`).replace(/\{\{|\}\}/g, (x) => x[0]);
      const s = norm(t);
      if (s && keep(s) && !out.has(s)) { out.add(s); where.set(s, path.relative(root, f)); }
    }
  }
  // Not read here (list them by hand in scripts/i18n-extra.json): lines built in a variable (&line, &text), the rule label (5th argument), and the start/finish lines of a task, which activity.rs writes with its own log() and log_run().
  // The Activity page shows every line the server writes with activity::log(app, bot, kind, TEXT, rule, ref): the text is the 4th argument.
  for (const f of walk(dir)) {
    if (/_tests?\.rs$/.test(f)) continue;
    const src = fs.readFileSync(f, "utf8").replace(/#\[cfg\(test\)\]\s*mod \w+ \{[\s\S]*$/, "");
    const call = /activity::log\(/g;
    let m;
    while ((m = call.exec(src))) {
      let d = 1, j = call.lastIndex, cur = j, str = false; const argv = [];
      while (d > 0 && j < src.length) {
        const c = src[j];
        if (str) { if (c === "\\") j++; else if (c === '"') str = false; }
        else if (c === '"') str = true;
        else if ("([{".includes(c)) d++;
        else if (")]}".includes(c)) d--;
        else if (c === "," && d === 1) { argv.push(src.slice(cur, j)); cur = j + 1; }
        j++;
      }
      argv.push(src.slice(cur, j - 1));
      const lit = argv[3] && /^\s*&?(?:format!\(\s*)?"((?:[^"\\]|\\.)*)"/.exec(argv[3]);
      if (!lit) continue;
      let t = lit[1].replace(/\\"/g, '"').replace(/\\n/g, " ").replace(/\\'/g, "'").replace(/\\\\/g, "\\");
      let n = 0; t = t.replace(/\{[a-z_0-9.]*(?::[^}]*)?\}/gi, () => `{${n++}}`).replace(/\{\{|\}\}/g, (x) => x[0]);
      const s = norm(t);
      if (s && !ignoreExact.has(s) && !ignoreRe.some((r) => r.test(s)) && !out.has(s)) { out.add(s); where.set(s, path.relative(root, f) + " (Activity line)"); }
    }
  }
  // Texts in the server's tables that the app shows (a provider's one-line description, a label in a JSON answer).
  const re2 = /"(?:title|label|sub|hint|note|desc|description|blurb|summary|message|empty|heading)"\s*:\s*"((?:[^"\\]|\\.)*)"/g;
  const re3 = /^\s*\("[a-z_0-9]+",\s*"[^"]+",\s*"([A-Z][^"]{12,})"/gm;
  for (const f of walk(dir)) {
    if (/_tests?\.rs$/.test(f)) continue;
    const src = fs.readFileSync(f, "utf8").replace(/#\[cfg\(test\)\]\s*mod \w+ \{[\s\S]*$/, "");
    for (const rx of [re2, re3]) { let m; rx.lastIndex = 0; while ((m = rx.exec(src))) { const s = norm(m[1].replace(/\\"/g, '"').replace(/\\n/g, " ")); if (s && /\s/.test(s) && /^[A-Z¿¡]/.test(s) && keep(s) && !codeish(s) && !out.has(s)) { out.add(s); where.set(s, path.relative(root, f)); } } }
  }
  try { for (const s of JSON.parse(fs.readFileSync(path.join(__dirname, "i18n-extra.json"), "utf8"))) { out.add(s); where.set(s, "scripts/i18n-extra.json"); } } catch { /* none */ }
}

function collect() {
  const out = { set: new Set() };
  const where = new Map();
  for (const f of files()) { const before = new Set(out.set); scan(f, out); for (const s of out.set) if (!before.has(s)) where.set(s, path.relative(root, f)); }
  for (const f of ["index.html", "login.html"]) { const before = new Set(out.set); htmlFile(path.join(webDir, f), out); for (const s of out.set) if (!before.has(s)) where.set(s, "web/" + f); }
  rustTexts(out.set, where);
  return { all: [...out.set].sort(), where };
}

function dictionary() {
  const file = path.join(webDir, "i18n", "es.js");
  const map = {};
  const sandbox = { MBI18N: { add: (m) => Object.assign(map, m), ready() {} } };
  const code = fs.readFileSync(file, "utf8");
  new Function("MBI18N", code)(sandbox.MBI18N);
  const n = {};
  for (const [k, v] of Object.entries(map)) { const [nk, nv] = canon(norm(k), String(v)); n[nk] = nv; }
  return n;
}

module.exports = { collect, dictionary, norm, canon };

if (require.main === module) {
  const { all, where } = collect();
  const dict = dictionary();
  const missing = all.filter((s) => !(s in dict));
  if (args.includes("--check")) {
    const bad = [];
    for (const [k, v] of Object.entries(dict)) {
      const a = (k.match(/\{\d+\}/g) || []).sort().join(), b = (String(v).match(/\{\d+\}/g) || []).sort().join();
      if (a !== b) bad.push(`holes differ: ${JSON.stringify(k)} -> ${JSON.stringify(v)}`);
      if (!String(v).trim()) bad.push(`empty: ${JSON.stringify(k)}`);
      if (/^(\{\d+\})+[A-Za-z¿¡]/.test(k)) bad.push(`a hole glued in front of a word (the icon is not text): ${JSON.stringify(k)}`);
      if (k === v && (ignoreExact.has(k) || ignoreRe.some((r) => r.test(k)))) bad.push(`same text in both languages and already in the ignore list (remove it from es.js): ${JSON.stringify(k)}`);
      if ((!/\s/.test(k) && /^[a-z]+([A-Z][a-z0-9]*|_[a-z0-9]+)+$/.test(k)) || /="/.test(k)) bad.push(`not a text people read (a code name): ${JSON.stringify(k)}`);
    }
    if (missing.length) { console.error(`${missing.length} text(s) have no Spanish yet (add them to web/i18n/es.js, or to scripts/i18n-ignore.json if they are not for people):`); for (const s of missing.slice(0, 80)) console.error(`  ${where.get(s)}: ${JSON.stringify(s)}`); if (missing.length > 80) console.error(`  ...and ${missing.length - 80} more`); }
    for (const b of bad) console.error("  " + b);
    if (missing.length || bad.length) process.exit(1);
    console.log(`i18n: ${all.length} texts found, all have Spanish.`);
  } else {
    const list = args.includes("--all") ? all : missing;
    const obj = {}; for (const s of list) obj[s] = "";
    console.log(JSON.stringify(obj, null, 1));
    console.error(`${all.length} texts found, ${missing.length} without Spanish.`);
  }
}
