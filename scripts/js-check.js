#!/usr/bin/env node
"use strict";
// Static JavaScript syntax + high-signal semantic checker using TypeScript (R4.3).
//   node scripts/js-check.js

const fs = require("fs");
const path = require("path");

let ts;
for (const base of [undefined, "/opt/node22/lib/node_modules", "/usr/lib/node_modules", "/usr/local/lib/node_modules"]) {
  try {
    ts = require(base ? path.join(base, "typescript") : "typescript");
    break;
  } catch { /* next */ }
}
if (!ts) {
  console.error("The TypeScript package is needed (npm i -g typescript).");
  process.exit(2);
}

const ROOT = path.resolve(__dirname, "..");
const SKIP = new Set([
  "web/kit/chart-4.4.1.umd.min.js",
  "web/kit/lucide-0.468.0.min.js",
  "web/kit/tailwind-3.4.17.js",
  "web/kit/design-1.js",
  "web/kit/whiteboard-1.js",
]);
// High-signal JS semantic bugs: duplicate property (1117), const reassign (2588), always-constant conditions (2872, 2873).
const HIGH_SIGNAL_SEMANTIC = new Set([1117, 2588, 2872, 2873]);

function collect(dir, out) {
  for (const name of fs.readdirSync(dir)) {
    const full = path.join(dir, name);
    const rel = path.relative(ROOT, full).split(path.sep).join("/");
    if (fs.statSync(full).isDirectory()) {
      if (rel !== "web/vendor") collect(full, out);
      continue;
    }
    if (!name.endsWith(".js") || name.endsWith(".min.js") || SKIP.has(rel)) continue;
    out.push(full);
  }
}

const files = [];
for (const dir of ["web", "scripts", "tests/e2e"]) collect(path.join(ROOT, dir), files);
files.sort();

const program = ts.createProgram(files, {
  allowJs: true,
  checkJs: true,
  noEmit: true,
  target: ts.ScriptTarget.ES2022,
  module: ts.ModuleResolutionKind ? undefined : ts.ModuleKind.CommonJS,
});

const failures = [];
for (const sf of program.getSourceFiles()) {
  const rel = path.relative(ROOT, sf.fileName).split(path.sep).join("/");
  if (!files.includes(path.resolve(sf.fileName))) continue;
  for (const d of program.getSyntacticDiagnostics(sf)) {
    const pos = d.file && d.start != null ? d.file.getLineAndCharacterOfPosition(d.start) : { line: 0, character: 0 };
    failures.push(`${rel}:${pos.line + 1}:${pos.character + 1} [syntax TS${d.code}] ${ts.flattenDiagnosticMessageText(d.messageText, " ")}`);
  }
  for (const d of program.getSemanticDiagnostics(sf)) {
    if (!HIGH_SIGNAL_SEMANTIC.has(d.code)) continue;
    if (d.code === 1117 && rel === "web/i18n/es.js") continue;
    const pos = d.file && d.start != null ? d.file.getLineAndCharacterOfPosition(d.start) : { line: 0, character: 0 };
    failures.push(`${rel}:${pos.line + 1}:${pos.character + 1} [semantic TS${d.code}] ${ts.flattenDiagnosticMessageText(d.messageText, " ")}`);
  }
}

if (failures.length) {
  console.error(`js-check: ${failures.length} issue(s):\n` + failures.join("\n"));
  process.exit(1);
}
console.log(`js-check: ${files.length} JS file(s) clean (0 syntax errors, 0 high-signal semantic bugs).`);
