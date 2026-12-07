// The message box's top line must stay whole (Rob's "line that fades", Nov 24): the row of Bot chips above it must not
// reach over it. Static check: the chip row's rule has no negative bottom margin / bottom padding that overlaps the box.
const fs = require("fs"), path = require("path");
const css = fs.readFileSync(path.join(__dirname, "..", "web/features/tidy-chat.css"), "utf8");
const m = css.match(/html \.gc-compose \.gc-strip \{[^}]*\}/);
let bad = 0;
if (!m) { console.error("FAIL chip row rule not found"); process.exit(1); }
const margin = (m[0].match(/margin:\s*([^;]+);/) || [])[1] || "";
const parts = margin.trim().split(/\s+/).map((x) => parseFloat(x));
const bottom = parts.length === 4 ? parts[2] : parts.length === 3 ? parts[2] : parts[0];
if (bottom < 0) { console.error("FAIL chip row reaches over the message box: margin-bottom " + bottom + "px"); bad++; }
console.log(bad ? "composer edge check: failed" : "composer edge check: ok");
process.exit(bad ? 1 : 0);
