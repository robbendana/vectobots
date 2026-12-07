// Unit checks for web/i18n.js (no browser): hole numbering, names stay, long text is left alone, dictionary words only where wanted.
//   node tests/i18n-unit.js
const fs = require("fs"), path = require("path"), assert = require("assert");
const SRC = fs.readFileSync(path.join(__dirname, "..", "web", "i18n.js"), "utf8");
// Loads i18n.js as a page would, with the choice kept on the device (null = nothing chosen) and the browser language; counts what it touches.
function load(stored, browser) {
  const seen = { observers: 0, walkers: 0, langWrites: 0 };
  const alert = () => "native", confirm = () => true, prompt = () => "";
  global.window = { alert, confirm, prompt };
  global.alert = alert; global.confirm = confirm; global.prompt = prompt;
  const root = { setAttribute() {}, getAttribute() { return "x"; } };
  Object.defineProperty(root, "lang", { get() { return "en"; }, set() { seen.langWrites++; } });
  global.document = { documentElement: root, createTreeWalker() { seen.walkers++; return { nextNode() { return null; } }; } };
  global.MutationObserver = class { constructor() { seen.observers++; } observe() {} disconnect() {} takeRecords() { return []; } };
  global.localStorage = { getItem: () => stored }; Object.defineProperty(global, "navigator", { value: { language: browser, languages: [browser] }, configurable: true, writable: true }); global.location = {};
  new Function(SRC)();
  return { I: window.MBI18N, seen, win: window };
}
// (a) nothing chosen = English, whatever the browser says; Automatic follows the browser; an explicit choice wins.
{
  assert.strictEqual(load(null, "es-MX").I.lang, "en");
  assert.strictEqual(load(null, "es-MX").I.pref, "");
  assert.strictEqual(load("auto", "es-MX").I.lang, "es");
  assert.strictEqual(load("auto", "en-US").I.lang, "en");
  assert.strictEqual(load("en", "es-MX").I.lang, "en");
  assert.strictEqual(load("es", "en-US").I.lang, "es");
  // sync() writes nothing to the server for the implicit default.
  let calls = 0; global.fetch = async () => { calls++; return { json: async () => ({}) }; };
  { const L = load(null, "es-MX"); L.I.sync().then(() => assert.strictEqual(calls, 0)); }
}
// (b) In English the word layer touches nothing: no tree walk, no observer, no wrapped dialogs, no change to <html lang>.
{
  const L = load(null, "es-MX");
  L.I.add({ "Save": "Guardar" }); L.I.ready(); L.I.walk({ nodeType: 1, tagName: "DIV", matches() { return false; }, closest() { return null; }, hasAttribute() { return false; } });
  assert.deepStrictEqual(L.seen, { observers: 0, walkers: 0, langWrites: 0 });
  assert.strictEqual(L.win.alert, global.alert); assert.strictEqual(L.win.confirm, global.confirm); assert.strictEqual(L.win.prompt, global.prompt);
  assert.strictEqual(L.I.tr("Save"), "Save");
  assert.strictEqual(L.I.t("Delete {0}?", "x"), "Delete x?");
}
{ const L = load("es", "en-US"); L.I.ready(); assert.strictEqual(L.seen.observers, 1); assert.strictEqual(L.seen.langWrites, 1); assert.notStrictEqual(L.win.alert, global.alert); }
const I = load("es", "es-MX").I;
const map = {};
new Function("MBI18N", fs.readFileSync(path.join(__dirname, "..", "web", "i18n", "es.js"), "utf8"))({ add: (m) => Object.assign(map, m), ready() {} });
I.add({ "Show earlier messages ({1})": "Mostrar mensajes anteriores ({1})", "{1}'s computer": "Computadora de {1}", "Delete {0}?": "¿Eliminar {0}?", "Done. Thanks!": "Listo. Gracias.", "Review of {0}": "Revisión de {0}" });
const eq = (a, b) => assert.strictEqual(a, b);
eq(I.tr("Show earlier messages (12)"), "Mostrar mensajes anteriores (12)");
eq(I.tr("Ana's computer"), "Computadora de Ana");
eq(I.tr("Review of Q3 budget"), "Revisión de Q3 budget");
eq(I.tr("Chief of staff"), "Chief of staff");   // a role or a title somebody wrote stays
eq(I.tr("Done. Thanks!"), "Listo. Gracias.");
eq(I.tr("Something nobody translated here"), "Something nobody translated here");
eq(I.tr("x".repeat(500) + " and the end"), "x".repeat(500) + " and the end");    // a paragraph nobody wrote an entry for stays
// Every pattern in the real dictionary answers fast on a 240-character text.
I.add(map); I.ready();
eq(I.tr("3 of 5"), "3 de 5");
eq(I.tr("Delete Research?"), "¿Eliminar Research?");      // a name inside a hole stays, and the longer entry wins the tie
eq(I.tr("Watch Ana's computer"), "Ver la computadora de Ana");
eq(I.tr("Open job: Q3 budget plan"), I.tr("Open job: {0}").replace("{0}", "Q3 budget plan"));
eq(I.tr("Page 2 of 9"), I.tr("Page 2 of 9")); // runs without error
eq(I.tr("  Save  "), "  " + map["Save"] + "  "); // spaces around are kept
// Activity and approval lines: our sentences read in Spanish, words somebody typed stay as written.
eq(I.tr("Started: Newsletter draft for May"), I.tr("Started: {0}").replace("{0}", "Newsletter draft for May"));
eq(I.tr("Routine: Oldham office report"), "Rutina: Oldham office report");
eq(I.tr("Started: Press release draft"), "Empezó: Press release draft");
eq(I.tr("Asked: Start a Huddle: Open questions (Ana, Bea)"), "Pidió tu visto bueno: Iniciar un Huddle: Open questions (Ana, Bea)");
eq(I.tr("Asked: Click \"Send message\" on example.com"), "Pidió tu visto bueno: Hacer clic en \"Send message\" en example.com");
eq(I.tr("Asked: Use the laptop: Open New Relic"), "Pidió tu visto bueno: Usar la laptop: Abrir New Relic");
eq(I.tr("Asked: Delete a folder: rm -rf build"), "Pidió tu visto bueno: Eliminar una carpeta: rm -rf build");
eq(I.tr("Routine: Check in"), "Rutina: Check in");   // a level name is translated only inside the sentence that names a level
eq(I.tr("Dial set to Check in"), "Por su cuenta: Avisar");
eq(I.tr("You denied: Bea wants quiet hours to start at 10 PM instead of 9 PM."), "Rechazaste: Bea quiere que las horas de silencio empiecen a las 10 PM en lugar de las 9 PM.");
eq(I.tr("Routine: Asked: Ana for the deck"), "Rutina: Asked: Ana for the deck");
const t0 = Date.now();
for (let i = 0; i < 200; i++) I.tr(("Bots find memories by words and then " + i + " ").repeat(6).slice(0, 239));
assert(Date.now() - t0 < 1500, `slow lookups: ${Date.now() - t0} ms for 200 texts`);
eq(I.tr("Checkout not working"), "Checkout not working"); // a typed title that ends like a count pill stays
eq(I.tr("Started: Launch plan · Preview"), I.tr("Started: Launch plan · Preview")); 
eq(I.tr("3 need you"), "3 te necesitan"); eq(I.tr("1.2 KB · Open").includes("Abrir"), true);
eq(I.tr("Let Anchor send messages, but always ask first.").includes("Anchor"), true);
// The network-wall refusal: the level in the first hole is translated, the reason in the second stays as the server wrote it.
eq(I.tr("This project's Network access is None, and this server cannot build the wall that makes it real (the server could not make a private network). The terminal was not started, so nothing ran with open network. Set Network access to Full, or ask whoever runs the server to allow user namespaces.").startsWith("El acceso a la red de este proyecto es Ninguno, y"), true);
eq(I.tr("This project's Network access is Limited, and this server cannot build the wall that makes it real (x). The terminal was not started, so nothing ran with open network. Set Network access to Full, or ask whoever runs the server to allow user namespaces.").includes("es Limitado, y"), true);
eq(I.tr("Maya was switched from none to anthropic-api (by you)."), "Maya cambió de none a anthropic-api (por ti).");
eq(I.tr("Maya was switched from claude-sub to deepseek (by a Bot)."), "Maya cambió de claude-sub a deepseek (por un Bot).");
console.log("i18n unit checks pass");
