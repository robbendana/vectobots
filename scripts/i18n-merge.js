#!/usr/bin/env node
// Adds translated chunks (JSON files of {"English": "Español"}) into web/i18n/es.js, keeping it sorted, one text per line.
//   node scripts/i18n-merge.js /tmp/i18n/out-*.json
"use strict";
const fs = require("fs"), path = require("path");
const { dictionary, norm, canon } = require("./i18n-extract.js");
const file = path.join(__dirname, "..", "web", "i18n", "es.js");
const dict = dictionary();
let added = 0, changed = 0;
for (const f of process.argv.slice(2)) {
  const part = JSON.parse(fs.readFileSync(f, "utf8"));
  for (const [k, v] of Object.entries(part)) {
    if (!String(v).trim()) continue;
    const [key, val] = canon(norm(k), String(v));
    if (!(key in dict)) added++; else if (dict[key] !== val) changed++;
    dict[key] = val;
  }
}
const keys = Object.keys(dict).sort((a, b) => a.localeCompare(b, "en"));
const body = keys.map((k) => `${JSON.stringify(k)}: ${JSON.stringify(dict[k])},`).join("\n");
fs.writeFileSync(file, `// Spanish (Mexico) dictionary: English text -> Spanish text. One text per line, sorted.\n// Add new texts here (scripts/i18n-extract.js lists the ones that are missing; scripts/i18n-merge.js adds translated files).\nMBI18N.add({\n${body}\n});\nMBI18N.ready();\n`);
console.log(`es.js: ${keys.length} texts (${added} new, ${changed} changed)`);
