// Logs carry an event word and a few safe fields. Anything that looks like an
// address, a token or an email is replaced, so a mistake cannot leak it.
const SAFE_KEYS = new Set(["route", "status", "reason", "name", "count", "released", "method"]);
const BAD =
  /(\d{1,3}\.){3}\d{1,3}|[0-9a-fA-F]{0,4}:[0-9a-fA-F]{0,4}:[0-9a-fA-F:]+|@|[A-Za-z0-9_-]{30,}|vb1\./;

export function makeLogger(sink = (line) => console.log(line)) {
  return function log(event, fields = {}) {
    const out = { event: String(event).slice(0, 40) };
    for (const [k, v] of Object.entries(fields)) {
      if (!SAFE_KEYS.has(k)) continue;
      const s = String(v);
      out[k] = BAD.test(s) ? "[redacted]" : s.slice(0, 40);
    }
    sink(JSON.stringify(out));
  };
}
