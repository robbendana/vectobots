// The board / web-page frame must never put the page on its own drawing layer (Rob's "double onion skin", Nov 21 and Nov 23).
// Static check on the CSS: no opacity or transition on a framed iframe, no rounded clip on a desktop board or framed page,
// and the safe-paint flag still goes on every framed page. Run: node tests/frame-paint-check.js
const fs = require("fs"), path = require("path");
const root = path.join(__dirname, "..", "web");
const css = ["features/artifacts.css", "features/boardview.css", "features/whiteboard.css", "features/tidy.css", "features/finish.css", "sober.css", "standard.css"]
  .map((f) => fs.readFileSync(path.join(root, f), "utf8")).join("\n").replace(/\/\*[\s\S]*?\*\//g, "");
const js = fs.readFileSync(path.join(root, "features/artifacts.js"), "utf8");
let bad = 0;
const fail = (m) => { console.error("FAIL " + m); bad++; };
for (const rule of css.match(/[^{}]*\biframe\b[^{}]*\{[^}]*\}/g) || []) {
  if (!/(rv-frame|rv-stage|rv-thumb)/.test(rule)) continue;
  if (/\bopacity\s*:/.test(rule)) fail("opacity on a framed iframe: " + rule.trim().slice(0, 120));
  if (/\btransition\s*:/.test(rule)) fail("transition on a framed iframe: " + rule.trim().slice(0, 120));
  if (/\b(filter|mix-blend-mode|will-change)\s*:/.test(rule)) fail("layer-making style on a framed iframe: " + rule.trim().slice(0, 120));
}
if (!/\.rv-stage:not\(\.file\):not\(\.phone\)[^{]*\{[^}]*border-radius:\s*0/.test(css)) fail("desktop board stage must not be rounded-clipped");
if (!/const PAINT = \/Windows\//.test(js)) fail("the Windows paint flag is gone");
if (!/rawUrl\(st\.art\.id, st\.v\)\}\$\{isWb\(\) \? \(PAINT \|\| "\?paint=safe"\)[^`]*: PAINT\}/.test(js)) fail("board frame lost the paint flag");
if (!/\$\{rawUrl\(a\.id, st\.v\)\}\$\{PAINT\}/.test(js)) fail("web page frame lost the paint flag");
if (!/const redrawOnce = /.test(js) || !/classList\.add\("ready"\);[^}]*redrawOnce\(stage\)/.test(js)) fail("the one-time redraw after load is gone");
console.log(bad ? bad + " problem(s)" : "frame paint check: ok");
process.exit(bad ? 1 : 0);
