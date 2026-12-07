// The waiting lines a Bot says in a live call: every temper has its own set in both languages, tips match across languages, lines stay short.
const fs = require("fs"), vm = require("vm");
const win = {}; vm.runInNewContext(fs.readFileSync(__dirname + "/../web/features/voicelines.js", "utf8"), { window: win });
const { L, TOPICS } = win.VoiceLines; const bad = [];
const TEMPERS = ["steady", "eager", "curious", "playful", "precise", "sleepy", "calm", "punctual"];
for (const lang of ["en", "es"]) {
  for (const t of TEMPERS) for (const g of ["ack", "wait", "quiet"]) {
    const a = L[lang][t]?.[g]; if (!a || a.length < 3) bad.push(`${lang}.${t}.${g} needs at least 3 lines`);
    (a || []).forEach((x) => { if (x.length > 100) bad.push(`${lang}.${t}.${g} too long: ${x}`); if (/\{name\}/.test(x)) bad.push(`${lang}.${t}.${g} has {name}`); });
  }
  for (const k of Object.keys(TOPICS)) if (!(L[lang].topic[k] || []).length) bad.push(`${lang}.topic.${k} missing`);
  if (!L[lang].handoff.every((x) => x.includes("{name}"))) bad.push(`${lang}.handoff must name the Bot`);
  L[lang].tips.forEach((x) => { if (x.t.length > 130) bad.push(`${lang} tip ${x.id} too long`); });
}
const ids = (l) => L[l].tips.map((t) => t.id).sort().join();
if (ids("en") !== ids("es")) bad.push("tips differ between English and Spanish");
// No two Bots' flavours are the same line.
for (const lang of ["en", "es"]) { const seen = new Map(); for (const t of TEMPERS) for (const g of ["ack", "wait", "quiet"]) for (const x of L[lang][t][g]) { if (seen.has(x)) bad.push(`${lang}: "${x}" in ${seen.get(x)} and ${t}`); seen.set(x, t); } }
if (bad.length) { console.log("FAIL\n" + bad.join("\n")); process.exit(1); }
console.log(`PASS voice lines: ${TEMPERS.length} tempers x 2 languages, ${L.en.tips.length} tips`);
