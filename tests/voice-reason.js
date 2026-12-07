// closeReason() picks the right plain line for Google's close reasons. Run: node tests/voice-reason.js
const fs = require("fs");
const src = fs.readFileSync(__dirname + "/../web/features/voice.js", "utf8");
const m = src.match(/function closeReason\(code, reason\) \{[\s\S]*?\n  \}\n/);
if (!m) { console.error("closeReason not found"); process.exit(1); }
const closeReason = new Function(m[0] + "; return closeReason;")();
const cases = [
  [1008, "models/gemini-live is not found for API version v1alpha, or is not supported for bidiGenerateContent.", /doesn't offer the live voice model/],
  [1008, "Method doesn't allow unregistered callers", /refused the call|isn't allowed/],
  [1007, "Unknown name \"x\" at 'setup'", /call setup/],
  [1008, "Quota exceeded for this project", /out of quota/],
  [1008, "RESOURCE_EXHAUSTED: too many requests", /out of quota/],
];
let bad = 0;
for (const [c, r, re] of cases) { const out = closeReason(c, r); if (!re.test(out) || (/generate/i.test(r) && /quota/.test(out))) { bad++; console.error("FAIL", r, "->", out); } }
if (bad) process.exit(1);
console.log("voice-reason ok:", cases.length);
