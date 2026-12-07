// The Sheet's calculator: a cell that starts with "=" is a formula. The file keeps the formula as text; the screen shows the answer.
// Pure functions, no page: MB.sx.calc(rows) gives { value(r, c), shown(r, c), isFormula(r, c) }.
// Behaviour follows the open spreadsheet rules (OpenDocument / LibreOffice Calc) for the small set used here.
(() => {
  "use strict";
  const colNum = (s) => { let n = 0; for (const ch of s.toUpperCase()) n = n * 26 + ch.charCodeAt(0) - 64; return n - 1; };
  const colName = (c) => { let s = ""; for (c += 1; c > 0; c = Math.floor((c - 1) / 26)) s = String.fromCharCode(65 + ((c - 1) % 26)) + s; return s; };
  const ERR = (code) => ({ err: code });
  const isErr = (v) => v && typeof v === "object" && "err" in v;
  const TOKENS = /\s*(?:(\d+\.?\d*(?:e[+-]?\d+)?|\.\d+)|("(?:[^"]|"")*")|(\$?[A-Za-z]{1,3}\$?\d+(?::\$?[A-Za-z]{1,3}\$?\d+)?)(?![\w(])|([A-Za-z_][A-Za-z0-9_.]*)(?=\()|(<>|<=|>=|[-+*\/^&=<>(),%:]))/y;

  function tokenize(src) {
    const out = []; TOKENS.lastIndex = 0; let i = 0;
    while (i < src.length) {
      if (/^\s*$/.test(src.slice(i))) break;
      TOKENS.lastIndex = i; const m = TOKENS.exec(src);
      if (!m) return null;
      i = TOKENS.lastIndex;
      if (m[1] != null) out.push({ t: "n", v: parseFloat(m[1]) });
      else if (m[2] != null) out.push({ t: "s", v: m[2].slice(1, -1).replace(/""/g, '"') });
      else if (m[3] != null) out.push({ t: "ref", v: m[3].replace(/\$/g, "") });
      else if (m[4] != null) out.push({ t: "fn", v: m[4].toUpperCase() });
      else out.push({ t: "op", v: m[5] });
    }
    return out;
  }

  function parseRef(s) {
    const [a, b] = s.split(":"), p = (x) => { const m = /^([A-Za-z]+)(\d+)$/.exec(x); return m ? [parseInt(m[2], 10) - 1, colNum(m[1])] : null; };
    const A = p(a), B = b ? p(b) : A; if (!A || !B) return null;
    return { r1: Math.min(A[0], B[0]), c1: Math.min(A[1], B[1]), r2: Math.max(A[0], B[0]), c2: Math.max(A[1], B[1]), range: !!b };
  }

  // value of a cell as typed: numbers become numbers, other text stays text, empty is null
  const NUMRE = /^\s*-?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?\s*$/i;
  function literal(v) { if (v == null || v === "") return null; const s = String(v).trim(); if (NUMRE.test(s)) return parseFloat(s); const p = /^(-?[\d,]*\.?\d+)\s*%$/.exec(s); if (p) return parseFloat(p[1].replace(/,/g, "")) / 100; const cu = /^[$€£]\s?(-?[\d,]*\.?\d+)$/.exec(s); if (cu) return parseFloat(cu[1].replace(/,/g, "")); return String(v); }

  function calc(rows) {
    const memo = new Map(), busy = new Set();
    const cellText = (r, c) => (rows[r] && rows[r][c] != null ? String(rows[r][c]) : "");
    function value(r, c) {
      const k = r + "," + c; if (memo.has(k)) return memo.get(k);
      const t = cellText(r, c);
      if (!(t.startsWith("=") && t.trim().length > 1)) { const v = literal(t); memo.set(k, v); return v; }
      if (busy.has(k)) return ERR("#CYCLE!");
      busy.add(k); let v;
      try { v = run(t.slice(1)); } catch { v = ERR("#ERROR!"); }
      busy.delete(k); memo.set(k, v); return v;
    }
    function run(src) {
      const tk = tokenize(src); if (!tk) return ERR("#ERROR!");
      let i = 0; const peek = () => tk[i], eat = () => tk[i++], isOp = (v) => tk[i] && tk[i].t === "op" && tk[i].v === v;
      const num = (v) => { if (isErr(v)) return v; if (v == null) return 0; if (typeof v === "number") return v; if (typeof v === "boolean") return v ? 1 : 0; const l = literal(v); return typeof l === "number" ? l : ERR("#VALUE!"); };
      const txt = (v) => (v == null ? "" : typeof v === "number" ? String(Math.round(v * 1e12) / 1e12) : String(v));
      const flat = (a) => a.flatMap((x) => (x && x.range ? x.vals : [x]));
      function args() { // function arguments; a range stays a list
        const out = []; if (isOp(")")) { eat(); return out; }
        for (;;) { out.push(expr(true)); if (isOp(",")) { eat(); continue; } if (isOp(")")) { eat(); break; } throw 0; }
        return out;
      }
      const nums = (a) => { const o = []; for (const x of flat(a)) { if (isErr(x)) return x; if (typeof x === "number") o.push(x); else if (typeof x === "boolean") o.push(x ? 1 : 0); } return o; };
      const FN = {
        SUM: (a) => { const n = nums(a); return isErr(n) ? n : n.reduce((s, x) => s + x, 0); },
        AVERAGE: (a) => { const n = nums(a); return isErr(n) ? n : n.length ? n.reduce((s, x) => s + x, 0) / n.length : ERR("#DIV/0!"); },
        MIN: (a) => { const n = nums(a); return isErr(n) ? n : n.length ? Math.min(...n) : 0; },
        MAX: (a) => { const n = nums(a); return isErr(n) ? n : n.length ? Math.max(...n) : 0; },
        COUNT: (a) => flat(a).filter((x) => typeof x === "number").length,
        COUNTA: (a) => flat(a).filter((x) => x != null && x !== "").length,
        ROUND: (a) => { const x = num(a[0]), d = a[1] === undefined ? 0 : num(a[1]); if (isErr(x)) return x; if (isErr(d)) return d; const f = 10 ** Math.trunc(d); return Math.round((x + Number.EPSILON * Math.sign(x)) * f) / f; },
        ABS: (a) => { const x = num(a[0]); return isErr(x) ? x : Math.abs(x); },
        IF: (a) => { const c = a[0]; if (isErr(c)) return c; const t = typeof c === "number" ? c !== 0 : typeof c === "boolean" ? c : !!c && String(c).toUpperCase() !== "FALSE"; return t ? (a[1] === undefined ? true : a[1]) : (a[2] === undefined ? false : a[2]); },
      };
      const cmp = (op, x, y) => { if (isErr(x)) return x; if (isErr(y)) return y; const bothN = typeof x === "number" && typeof y === "number"; const X = bothN ? x : txt(x).toLowerCase(), Y = bothN ? y : txt(y).toLowerCase(); return op === "=" ? X === Y : op === "<>" ? X !== Y : op === "<" ? X < Y : op === ">" ? X > Y : op === "<=" ? X <= Y : X >= Y; };
      function expr(keepRange) {
        let l = concat(keepRange);
        while (peek() && peek().t === "op" && /^(=|<>|<=|>=|<|>)$/.test(peek().v)) { const op = eat().v; l = cmp(op, one(l), one(concat())); }
        return l;
      }
      const one = (v) => (v && v.range ? (v.vals.length === 1 ? v.vals[0] : ERR("#VALUE!")) : v);
      function concat(keepRange) { let l = add(keepRange); while (isOp("&")) { eat(); const r = add(); l = isErr(one(l)) ? one(l) : isErr(one(r)) ? one(r) : txt(one(l)) + txt(one(r)); } return l; }
      function add(keepRange) { let l = mul(keepRange); while (isOp("+") || isOp("-")) { const op = eat().v, r = num(one(mul())); const a = num(one(l)); l = isErr(a) ? a : isErr(r) ? r : op === "+" ? a + r : a - r; } return l; }
      function mul(keepRange) { let l = pow(keepRange); while (isOp("*") || isOp("/")) { const op = eat().v, r = num(one(pow())); const a = num(one(l)); l = isErr(a) ? a : isErr(r) ? r : op === "*" ? a * r : r === 0 ? ERR("#DIV/0!") : a / r; } return l; }
      function pow(keepRange) { let l = unary(keepRange); if (isOp("^")) { eat(); const r = num(one(pow())), a = num(one(l)); l = isErr(a) ? a : isErr(r) ? r : a ** r; } return l; }
      function unary(keepRange) { if (isOp("-")) { eat(); const v = num(one(unary())); return isErr(v) ? v : -v; } if (isOp("+")) { eat(); return unary(keepRange); } return post(keepRange); }
      function post(keepRange) { let v = atom(keepRange); while (isOp("%")) { eat(); const n = num(one(v)); v = isErr(n) ? n : n / 100; } return v; }
      function atom(keepRange) {
        const t = eat(); if (!t) throw 0;
        if (t.t === "n") return t.v; if (t.t === "s") return t.v;
        if (t.t === "ref") {
          const R = parseRef(t.v); if (!R) return ERR("#REF!");
          if (R.r2 >= 100000 || R.c2 >= 1000) return ERR("#REF!");
          if (!R.range) return value(R.r1, R.c1);
          const maxR = rows.length - 1, maxC = rows.reduce((m, x) => Math.max(m, x.length), 0) - 1, vals = []; // cells past the sheet are empty: never looped over
          for (let r = R.r1; r <= Math.min(R.r2, maxR); r++) for (let c = R.c1; c <= Math.min(R.c2, maxC); c++) vals.push(value(r, c));
          const o = { range: true, vals }; if (!keepRange) { return ERR("#VALUE!"); } return o;
        }
        if (t.t === "fn") { eat(); const f = FN[t.v]; if (!isOp(")") && !tk[i]) throw 0; const a = args(); if (!f) return ERR("#NAME?"); return f(a); }
        if (t.t === "op" && t.v === "(") { const v = expr(keepRange); if (!isOp(")")) throw 0; eat(); return v; }
        throw 0;
      }
      const v = expr(false); if (i < tk.length) return ERR("#ERROR!");
      const o = one(v); return o == null ? 0 : o;
    }
    const isFormula = (r, c) => { const t = cellText(r, c); return t.startsWith("=") && t.trim().length > 1; };
    return { value, isFormula, isErr,
      shown(r, c) { if (!isFormula(r, c)) return cellText(r, c); const v = value(r, c); if (isErr(v)) return v.err; if (v == null) return ""; if (typeof v === "number") return String(Math.round(v * 1e10) / 1e10); if (typeof v === "boolean") return v ? "TRUE" : "FALSE"; return String(v); } };
  }
  // Move the cell names in a formula when rows or columns are inserted or removed. kind: "row" | "col"; at: index; by: +1 or -1.
  // Only cell names are changed, never words inside quotes; a range shrinks when its first or last line is removed.
  const REF = /(?<![A-Za-z0-9_$.])(\$?)([A-Za-z]{1,3})(\$?)(\d+)(?::(\$?)([A-Za-z]{1,3})(\$?)(\d+))?(?![\w(])/g;
  function mapFormula(f, fn) { return f.split(/("(?:[^"]|"")*")/).map((part, i) => (i % 2 ? part : part.replace(REF, fn))).join(""); }
  // Two lines swap places: a single-cell reference to one now points to the other, so the numbers keep their meaning.
  // A range keeps its ends when both swapped lines are inside it or both outside (a total over a block stays the same block).
  // When only one of them is inside, that line leaves the block: the range gives up that end, so a total never counts itself.
  function swapRefs(f, kind, a, b) {
    const sw = (i) => (i === a ? b : i === b ? a : i);
    return mapFormula(f, (m, d1, cl, d2, rw, e1, cl2, e2, rw2) => {
      const put = (c, r, x, y) => x + colName(c) + y + (r + 1);
      let c = colNum(cl), r = parseInt(rw, 10) - 1;
      if (cl2 == null) { if (kind === "row") r = sw(r); else c = sw(c); return put(c, r, d1, d2); }
      let c2 = colNum(cl2), r2 = parseInt(rw2, 10) - 1;
      let lo = kind === "row" ? r : c, hi = kind === "row" ? r2 : c2; const flip = lo > hi; if (flip) [lo, hi] = [hi, lo];
      const ina = a >= lo && a <= hi, inb = b >= lo && b <= hi;
      if (ina !== inb) { const x = ina ? a : b; if (lo < hi) { if (x === lo) lo++; else if (x === hi) hi--; } }
      if (flip) [lo, hi] = [hi, lo];
      if (kind === "row") { r = lo; r2 = hi; } else { c = lo; c2 = hi; }
      return put(c, r, d1, d2) + ":" + put(c2, r2, e1, e2);
    });
  }
  function shiftRefs(f, kind, at, by) {
    const one = (i, isEnd) => { // the new index of a line, or null when it was removed
      if (by > 0) return i >= at ? i + by : i;
      if (i === at) return null; return i > at ? i - 1 : i;
    };
    return mapFormula(f, (m, d1, cl, d2, rw, e1, cl2, e2, rw2) => {
      let c = colNum(cl), r = parseInt(rw, 10) - 1;
      const put = (c, r, a, b) => a + colName(c) + b + (r + 1);
      if (cl2 == null) { const k = kind === "row" ? r : c, n = one(k); if (n == null) return "#REF!"; return kind === "row" ? put(c, n, d1, d2) : put(n, r, d1, d2); }
      let c2 = colNum(cl2), r2 = parseInt(rw2, 10) - 1;
      let a = kind === "row" ? r : c, b = kind === "row" ? r2 : c2;
      if (by < 0) { if (a === at && b === at) return "#REF!"; if (a === at) { /* first line removed: the next one becomes the first */ } else a = one(a); if (b === at) b = b - 1; else b = one(b); if (a === at && by < 0) a = at; }
      else { a = one(a); b = one(b); }
      return kind === "row" ? put(c, a, d1, d2) + ":" + put(c2, b, e1, e2) : put(a, r, d1, d2) + ":" + put(b, r2, e1, e2);
    });
  }
  window.MB = window.MB || {}; MB.sx = Object.assign(MB.sx || {}, { calc, shiftRefs, swapRefs, mapFormula, colName, colNum, literal, parseRef });
})();
