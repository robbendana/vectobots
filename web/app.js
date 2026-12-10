// Thin client: all state lives on the server. Live updates come over /api/events.

// Bot faces: the Blocks set (web/faces.js, web/faces.css). A face is a square poster tile in the Bot's colour.
// The stored shape id is kept as it is; Faces.shapeFor maps old ids to a Blocks shape.
// Temper: how a Bot moves. Unset, it follows the shape (the fixed map below).
const TEMPERS = ["steady", "eager", "curious", "playful", "precise", "sleepy", "calm", "punctual"];
const TEMPER_OF = { visor: "steady", sunrise: "eager", corner: "curious", split: "playful", arch: "precise", slope: "sleepy", ring: "calm", bars: "punctual", wave: "playful", steps: "eager" };
const TEMPO = { steady: 1.25, eager: 0.8, curious: 1, playful: 1.1, precise: 0.85, sleepy: 1.7, calm: 1.45, punctual: 0.9 };
const POKE = { steady: "nod", eager: "hop", curious: "tilt", playful: "spin", precise: "snap", sleepy: "squash", calm: "sway", punctual: "tick" };
const TEMPER_NAME = { steady: "Steady", eager: "Eager", curious: "Curious", playful: "Playful", precise: "Precise", sleepy: "Sleepy", calm: "Calm", punctual: "Punctual" };
const SHAPE_ORDER = ["visor", "sunrise", "corner", "split", "arch", "slope", "ring", "bars", "wave", "steps"];
const temperOf = (b) => (TEMPERS.includes(b?.temper) ? b.temper : TEMPER_OF[Faces.shapeFor(b?.shape)] || "steady");
// A Bot's cell carries --poke and --tempo; a face carries --tempo and data-temper.
const pokeVars = (b) => `--c:${esc(fixColor(b.color))};--poke:poke-${POKE[temperOf(b)]};--tempo:${TEMPO[temperOf(b)]}`;

// Faces.svg mixes the colour with parseInt(hex.slice(1), 16), so it needs "#rrggbb". The server only stores that form, but a 3-digit hex, an
// rgb() value or a colour name must never reach it as it is: this turns any CSS colour into "#rrggbb" (grey when it is not a colour).
const colorFix = {};
function fixColor(c) {
  const raw = String(c ?? "").trim();
  if (/^#[0-9a-f]{6}$/i.test(raw)) return raw;
  if (colorFix[raw]) return colorFix[raw];
  let out = "#7a7a7a";
  const short = /^#([0-9a-f])([0-9a-f])([0-9a-f])$/i.exec(raw);
  if (short) out = `#${short[1]}${short[1]}${short[2]}${short[2]}${short[3]}${short[3]}`;
  else {
    try {
      // The canvas parses any CSS colour and reads it back as "#rrggbb" or "rgba(...)". An unparseable one leaves whatever was there
      // before, so it is tried after two different starting colours: only a real colour reads back the same both times.
      const g = document.createElement("canvas").getContext("2d");
      const read = (start) => { g.fillStyle = start; g.fillStyle = raw; return String(g.fillStyle); };
      const v = read("#010203");
      if (v === read("#fefdfc")) {
        const rgb = /^rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(v);
        if (/^#[0-9a-f]{6}$/i.test(v)) out = v;
        else if (rgb) out = "#" + [rgb[1], rgb[2], rgb[3]].map((n) => (+n).toString(16).padStart(2, "0")).join("");
      }
    } catch { /* keep the grey */ }
  }
  return (colorFix[raw] = out);
}

// One face. T is the visible tile in px; the svg is drawn a little larger (the tile is 38 of 48) with a negative margin,
// so layout is by tile. o: { state, still, dot, temper, seed, big }. Faces in lists and small repeated spots carry
// "in-list" (loud moods settle there); the one big face on a page (o.big) leaves it off.
function faceHtml(b, T, state, o = {}) {
  const size = Math.round((T * 48) / 38), m = (size - T) / 2, temper = o.temper || temperOf(b), col = fixColor(b.color);
  const h = `<span class="fw ${state}${T < 32 ? " sm" : ""}${o.big ? "" : " in-list"}" ${o.fixed ? "" : `data-bot="${esc(b.id || "")}" `}data-t="${T}" data-temper="${temper}" style="--c:${esc(col)};--tempo:${TEMPO[temper]};margin:-${m}px">${Faces.svg(b.shape, col, size, { state, seed: o.seed || b.id || `${b.color}${b.shape}` })}${state === "needs" && o.dot !== false ? '<i class="dot"></i>' : ""}</span>`;
  return o.still ? `<span class="still">${h}</span>` : h;
}
// The old call used by the feature files: a still face, `size` is the visible tile. Bots in the page keep working with it.
function avatar(color, shape = "visor", size = 48, seed) {
  return faceHtml({ color, shape, id: "" }, size, "idle", { still: true, dot: false, seed: seed ?? `${color}${shape}`, temper: TEMPER_OF[Faces.shapeFor(shape)] });
}
// A big poster: the Bot's tile without eyes, faint, behind a corner of a card or the chat header.
const poster = (b, size) => Faces.svg(b.shape, fixColor(b.color), size, { seed: b.id });

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

// localStorage can throw (private windows, blocked site data). Reads fall back, writes are skipped.
const store = {
  get(key) { try { return localStorage.getItem(key); } catch { return null; } },
  set(key, v) { try { localStorage.setItem(key, v); } catch { /* keep going */ } },
};

// Unsent text in the message box, kept per Bot (in the page and in this browser) and put back when you return to that Bot or reload.
const inputDrafts = {};
const draftKey = (id) => `mb-draft:${id}`;
function saveDraft(id, text) {
  if (!id) return;
  if (text) { inputDrafts[id] = text; store.set(draftKey(id), text); }
  else { delete inputDrafts[id]; try { localStorage.removeItem(draftKey(id)); } catch { /* keep going */ } }
}
const loadDraft = (id) => inputDrafts[id] ?? store.get(draftKey(id)) ?? "";
// Messages typed to a Bot that the server did not take: shown on their own bubble with "Not sent. Tap to retry." botId -> [{ id, text, at, why }]
const failedSends = {};
let failedSendN = 0;

// Icons: 16 px, 1.6 stroke (the drawings from the redesign prototype).
const I = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
const IC = {
  home: I('<path d="M4 10.5L12 4l8 6.5V19a1 1 0 0 1-1 1h-4.5v-5.5h-5V20H5a1 1 0 0 1-1-1z"/>'),
  boards: I('<rect x="3.5" y="4" width="17" height="16" rx="2.5"/><path d="M9.2 8.5v7.5M14.8 8.5v4.5"/>'),
  folder: I('<path d="M3.5 7a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8A1.5 1.5 0 0 1 20.5 9.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z"/>'),
  gear: I('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>'),
  bots: I('<rect x="5" y="8" width="14" height="10" rx="3"/><path d="M12 8V5M9.5 12.5v1.5M14.5 12.5v1.5"/>'),
  right: I('<path d="M9 6l6 6-6 6"/>'),
  check: I('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
  alert: I('<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5v5M12 16h.01"/>'),
  monitor: I('<rect x="3.5" y="4.5" width="17" height="11.5" rx="1.5"/><path d="M9 20h6M12 16v4"/>'),
  x: I('<path d="M6 6l12 12M18 6L6 18"/>'),
  hand: I('<path d="M5 4l5.5 15 2.2-6.3L19 10.5z"/>'),
  info: I('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01"/>'),
  back: I('<path d="M15 6l-6 6 6 6"/>'),
  chev: I('<path d="M6 9l6 6 6-6"/>'),
  search: I('<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>'),
  coin: I('<path d="M12 3.5v17M16.5 7.5c-.8-1.3-2.4-2-4.5-2-2.5 0-4 1.3-4 3 0 4 9 2 9 6.500 0 1.900-1.800 3.200-4.500 3.200-2.300 0-4-.9-4.800-2.400"/>'),
  more: I('<circle cx="5.5" cy="12" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="18.5" cy="12" r="1.4"/>'),
  vault: I('<rect x="5" y="10.5" width="14" height="9.5" rx="2.2"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5M12 14.2v2.3"/>'),
  apps: I('<rect x="4" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5"/><path d="M16.75 13.5V20M13.5 16.75H20"/>'),
};
const STAR = '<svg class="star" viewBox="0 0 24 24" aria-label="Main Bot"><path d="M12 2l3 7 7 .6-5.3 4.7 1.6 7.2L12 17.8 5.7 21.5l1.6-7.2L2 9.6 9 9z"/></svg>';
// Icons for the two pages in the left column, by id. Other pages bring their own.
const NAV_ICONS = { waiting: IC.home, library: IC.folder, make: IC.boards };
const HARNESS_NAMES = { claude: "Claude Code", codex: "Codex", agy: "Antigravity", pi: "Pi" };

// ---- Links inside replies ----
// A Bot names a file or a Board with [Title](file:3) or [Title](board:7). A long web address shows only its host name.
// A file path that slips through shows as the file's name: tap to open it when the app can, or to see where it is.
const LINK_IC = {
  file: '<svg class="mb-fl-ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 3.5h6.5L18 8v12a.5.5 0 0 1-.5.5h-10A.5.5 0 0 1 7 20z"/><path d="M13.5 3.5V8H18"/></svg>',
  board: '<svg class="mb-fl-ic" viewBox="0 0 24 24" aria-hidden="true"><rect x="3.5" y="4" width="17" height="16" rx="2.5"/><path d="M9.2 8.5v7.5M14.8 8.5v4.5"/></svg>',
};
const urlLabel = (u) => {
  const m = /^(https?:\/\/)([^/?#\s]+)([^\s]*)$/.exec(u.replace(/[.,;:!?]+$/, ""));
  if (!m || m[3].length < 12) return u; // a short address reads fine as it is
  return m[2].replace(/^www\./, "");
};
const PATH_RE = /(^|[\s(>;])((?:~\/|\/)(?:[\w.@+%~-]+\/)+[\w.@+%~-]+)/g;
const pathInfo = new Map(); // path -> { name, id? } | null (checked, nothing to open); missing = not asked yet
let pathQueue = new Set(), pathTimer = 0;
const pathName = (p) => { const n = p.split("/").pop() || p; try { return decodeURIComponent(n); } catch { return n; } };
function pathChip(path) {
  const info = pathInfo.get(path), name = esc(info?.name || pathName(path));
  if (info === undefined) { pathQueue.add(path); clearTimeout(pathTimer); pathTimer = setTimeout(flushPaths, 350); }
  if (info) {
    const href = info.id ? `/api/files/${info.id}` : `/api/files/open?path=${encodeURIComponent(path)}`;
    return `<span class="mb-path" data-path="${esc(path)}" data-state="known"><a class="mb-fl" href="${href}" target="_blank" rel="noopener">${LINK_IC.file}${name}</a></span>`;
  }
  return `<span class="mb-path" data-path="${esc(path)}" data-state="${info === null ? "none" : "ask"}"><button type="button" class="mb-fl" data-loc>${LINK_IC.file}${name}</button> <button type="button" class="mb-loc" data-loc>Show location</button><span class="mb-locpath" hidden><code>${esc(path)}</code></span></span>`;
}
async function flushPaths() {
  mdCache.clear(); mdChars = 0; // a path chip turns into a real link once the server answered: the next draw must build it again
  const paths = [...pathQueue].slice(0, 40);
  pathQueue = new Set([...pathQueue].slice(40));
  let map = {};
  try { map = await api("POST", "/api/files/links", { paths }); } catch { return; } // offline: the chips stay as they are, and the next draw asks again
  for (const p of paths) pathInfo.set(p, map[p] || null);
  mdCache.clear(); mdChars = 0; // a draw during the lookup cached the chip in its "ask" form: clear again now that the answers are known
  for (const el of document.querySelectorAll('.mb-path[data-state="ask"]')) {
    const info = pathInfo.get(el.dataset.path);
    if (info) el.outerHTML = pathChip(el.dataset.path);
    else if (info === null) el.dataset.state = "none";
  }
  if (pathQueue.size) pathTimer = setTimeout(flushPaths, 350);
}
// Works on text that is already escaped. Used by the Markdown reader and by the pages that draw Bot text themselves.
function linkify(h) {
  const link = (kind, href) => (_, t, id) => `<a class="mb-fl" href="${href}${id}" ${kind === "file" ? 'target="_blank" rel="noopener"' : ""}>${LINK_IC[kind]}${t}</a>`;
  const chips = []; // chips are put in last, so no later rule reads the text inside them
  const hold = (p) => `\u0001${chips.push(pathChip(p)) - 1}\u0001`;
  const keep = (html) => `\u0001${chips.push(html) - 1}\u0001`; // code that is more than a path (a command) stays as written
  return h
    .replace(/\[([^\]]+)\]\(file:(\d+)\)/g, link("file", "/api/files/"))
    .replace(/\[([^\]]+)\]\(board:(\d+)\)/g, link("board", "#view=review&amp;a="))
    .replace(/<code>((?:~\/|\/)(?:[\w.@+%~-]+\/)+[\w.@+%~-]+)<\/code>/g, (_, p) => hold(p))
    .replace(/<code>[^<]*<\/code>/g, keep)
    .replace(PATH_RE, (_, pre, p) => { const t = /[.,]+$/.exec(p)?.[0] || ""; return pre + hold(t ? p.slice(0, -t.length) : p) + t; })
    .replace(/\u0001(\d+)\u0001/g, (_, i) => chips[i]);
}
document.addEventListener("click", (e) => { // a tap on a cut mark opens the bubble's "Show full text"
  const m = e.target.closest?.(".cut-mark[data-fold]");
  if (m) { const d = m.closest(".bubble")?.querySelector(".tech-fold"); if (d) d.open = true; }
});
document.addEventListener("click", (e) => {
  const b = e.target.closest?.(".mb-path [data-loc]");
  if (!b) return;
  const box = b.closest(".mb-path"), where = box.querySelector(".mb-locpath"), more = box.querySelector(".mb-loc");
  where.hidden = !where.hidden;
  more.textContent = where.hidden ? "Show location" : "Hide location";
});

// Small, safe Markdown: escape first, then add formatting. The answer for a text never changes, so the last 600 are kept: a redraw of a long
// chat then costs almost nothing for the messages that did not change.
const mdCache = new Map();
let mdChars = 0;
function md(src, fold) {
  if (typeof src !== "string" || src.length > 20000) return mdDraw(src, fold);
  const key = fold ? "\u0003" + src : src;
  let h = mdCache.get(key);
  if (h === undefined) {
    h = mdDraw(src, fold); mdCache.set(key, h); mdChars += src.length + h.length;
    while ((mdCache.size > 600 || mdChars > 2000000) && mdCache.size > 1) { const k = mdCache.keys().next().value; mdChars -= k.length + mdCache.get(k).length; mdCache.delete(k); }
  }
  return h;
}
function mdDraw(src, fold) {
  const blocks = [];
  let s = esc(src).replace(/```[^\n]*\n([\s\S]*?)```/g, (_, code) => `\u0000${blocks.push(code) - 1}\u0000`);
  const inline = (t) => linkify(inlineText(t));
  const inlineText = (t) => t
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>")
    .replace(/~~([^~\n]+)~~/g, "<s>$1</s>")
    .replace(/\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>')
    .replace(/(^|[\s(])(https?:\/\/[^\s<)]+)/g, (_, pre, u) => `${pre}<a href="${u}" target="_blank" rel="noopener">${urlLabel(u)}</a>`);
  // A pipe table is a header line, a |---|---| line, then rows. It draws as a real table that scrolls sideways inside its bubble.
  const cells = (l) => l.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map((c) => c.trim());
  const isSep = (l) => /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(l) && l.includes("-") && (l.includes("|") || /^\s*:?-{2,}/.test(l));
  const tableAt = (lines, i) => lines[i].includes("|") && i + 1 < lines.length && isSep(lines[i + 1]) && cells(lines[i]).length === cells(lines[i + 1]).length;
  const table = (rows) => {
    const head = cells(rows[0]), body = rows.slice(2).map(cells);
    const al = cells(rows[1]).map((c) => (/^:-+:$/.test(c) ? "center" : /-:$/.test(c) ? "right" : ""));
    const td = (tag, c, k) => `<${tag}${al[k] ? ` style="text-align:${al[k]}"` : ""}>${inline(c || "")}</${tag}>`;
    return `<div class="md-table"><table><thead><tr>${head.map((c, k) => td("th", c, k)).join("")}</tr></thead><tbody>${body.map((r) => `<tr>${head.map((_, k) => td("td", r[k], k)).join("")}</tr>`).join("")}</tbody></table></div>`;
  };
  // A list of bullets or numbers. One level of nesting: a line indented by two or more spaces sits under the item above it.
  const ITEM = /^(\s*)([-*]|\d+[.)]) +(.*)$/;
  const listHtml = (lines) => {
    const items = [];
    for (const l of lines) {
      const m = ITEM.exec(l), kind = /\d/.test(m[2]) ? "ol" : "ul";
      if (m[1].length >= 2 && items.length) { const last = items[items.length - 1]; (last.kids ||= { kind, rows: [] }).rows.push(m[3]); }
      else { const tk = /^\[( |x|X)\] (.*)$/.exec(m[3]); items.push({ kind, text: tk ? tk[2] : m[3], tk: tk ? (tk[1] === " " ? "0" : "1") : null, kids: null }); }
    }
    const out = [];
    for (let i = 0; i < items.length;) {
      let j = i; while (j < items.length && items[j].kind === items[i].kind) j++;
      out.push(`<${items[i].kind}>${items.slice(i, j).map((it) => `<li${it.tk != null ? ` class="tk" data-tk="${it.tk}"` : ""}>${inline(it.text)}${it.kids ? `<${it.kids.kind}>${it.kids.rows.map((r) => `<li>${inline(r)}</li>`).join("")}</${it.kids.kind}>` : ""}</li>`).join("")}</${items[i].kind}>`);
      i = j;
    }
    return out.join("");
  };
  return s.split(/\n{2,}/).map((para) => {
    const lines = para.split("\n");
    if (/^\u0000\d+\u0000$/.test(para.trim())) return para.trim();
    // Walk the lines: tables, lists and plain text can sit in one paragraph (no blank line between them).
    const out = []; let i = 0;
    while (i < lines.length) {
      if (tableAt(lines, i)) {
        let j = i + 2; while (j < lines.length && lines[j].includes("|") && lines[j].trim()) j++;
        out.push(table(lines.slice(i, j))); i = j; continue;
      }
      if (ITEM.test(lines[i])) {
        let j = i; while (j < lines.length && ITEM.test(lines[j])) j++;
        out.push(listHtml(lines.slice(i, j))); i = j; continue;
      }
      let j = i; while (j < lines.length && !tableAt(lines, j) && !ITEM.test(lines[j])) j++;
      const text = lines.slice(i, j), h = text.length === 1 && text[0].match(/^#{1,4} (.*)$/);
      out.push(h ? `<p><strong>${inline(h[1])}</strong></p>` : `<p>${text.map(inline).join("<br>")}</p>`);
      i = j;
    }
    return out.join("");
  }).join("").replace(/\u0000(\d+)\u0000/g, (_, i) => fold ? `<details class="tech-fold"><summary>${MB.t("Show technical detail")}</summary><pre><code>${blocks[i]}</code></pre></details>` : `<pre><code>${blocks[i]}</code></pre>`);
}
// What a Bot writes shows in plain words in the chat: no commands, long paths, ids, stack lines or odd characters. Code blocks fold behind
// "Show technical detail". The twin of server/src/plain.rs. Nothing stored changes; only what is drawn.
const PLAIN_CMD = new Set("botctl git npm npx cargo curl wget sudo cd ls rm mv cp cat grep sed awk chmod chown python python3 pip node docker systemctl ssh scp make bash sh echo export kill tail head find tar unzip apt brew yarn pnpm rustc go java psql sqlite3".split(" "));
const plainOdd = /[\u0000-\u0004\u0006-\u0008\u000b-\u001f\u007f-\u009f\u200b-\u200f\u2028-\u202e\u2060-\u2064\ufeff\ufffd\u00ad\u2500-\u259f]/g;
const plainHexLong = (w) => w.length >= 12 && w.length <= 40 && /^[0-9a-f]+$/.test(w) && /\d/.test(w) && /[a-f]/.test(w); // lowercase and long: a machine id, not a word
const plainId = (w, afterLabel) => {
  w = w.replace(/^[^\w-]+|[^\w-]+$/g, "");
  if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/.test(w) || plainHexLong(w)) return true;
  if (afterLabel && /^[0-9a-f]{7,40}$/i.test(w) && /\d/.test(w) && /[a-f]/i.test(w)) return true; // "id 3fa9c2d1", "commit 9be9af4"
  return /^[a-z]{1,5}_[0-9a-f]{8,}$/.test(w);
};
const plainCommandish = (t) => { t = t.trim().replace(/^\$\s*/, ""); return / --|^--|\(\)|=>|::|[{;|]|&&/.test(t) || PLAIN_CMD.has(t.split(/\s+/)[0]); };
const plainPathName = (w) => {
  const core = w.replace(/^[("'“‘,;:]+|[)"'”’,;:.!?]+$/g, "");
  if (/:\/\//.test(core)) return null;
  const win = /^[A-Za-z]:[\\/]/.test(core), rooted = win || /^(~\/|\/)/.test(core);
  const parts = core.split(/[\\/]/).filter(Boolean), last = parts[parts.length - 1] || "";
  const fileEnd = /\.[A-Za-z][A-Za-z0-9]{0,4}$/.test(last) && parts.slice(0, -1).every((q) => !q.includes(".") || /^\.\w/.test(q) || /^\.\.?$/.test(q)) && !/^(?:www\.|[\w-]+\.(?:com|org|net|io|mx|es|app|dev)$)/i.test(parts[0]);
  if (parts.length >= 2 && (rooted || fileEnd) && parts.every((q, i) => (win && i === 0 && q.length === 2) || /^[\w.@+%~ -]+$/u.test(q))) return last;
  return null;
};
// Anything taken out of the words leaves one small mark ("…"), never a hole. The bubble gets one fold at the end, "Show full text", with the
// message exactly as the Bot wrote it. One-line places (noFold) show the mark only. `who` names the Bot for a message that is only technical.
const CUT = "\u0005";
function plainSrc(src, noFold, who) {
  if (typeof src !== "string" || !src) return src;
  if (src.length > 20000) return src;
  src = src.replace(/\u001b\[[0-9;?]*[A-Za-z]/g, "");
  const out = []; let fence = null;
  const isMachineLine = (t) => /^at .+\(.+:\d+:\d+\)/.test(t) || /^Traceback \(/.test(t) || /^thread '.*panicked/.test(t) || /^error\[E\d+\]/.test(t) || /^File ".+", line \d+/.test(t) || /^\$ +(?:\S+\/)?(?:botctl|git|npm|npx|cargo|curl|wget|sudo|cd|ls|rm|mv|cp|cat|grep|python3?|pip|node|docker|systemctl|ssh|make|bash|sh|echo)\b/.test(t) || ((t.startsWith("{") || t.startsWith("[{")) && t.length > 40 && /[}\]]$/.test(t));
  const STOP = /^(from|to|and|for|at|in|on|with|so|then|but|or|because|which|that)$/i;
  for (const line of src.split("\n")) {
    const f = /^\s*```/.test(line);
    if (f) { if (fence) { out.push(CUT); fence = null; } else fence = true; continue; }
    if (fence) continue;
    if (isMachineLine(line.trimStart())) { out.push(CUT); continue; }
    const parts = line.split("`");
    let text = "";
    parts.forEach((p, i) => {
      if (i % 2 === 1 && parts.length % 2 === 1) {
        if (plainCommandish(p) || plainId(p, false)) { text += ` ${CUT} `; return; }
        text += plainPathName(p) && /^(~\/|\/)/.test(p) ? "`" + p + "`" : p; // a full path stays a code span: the file chip handles it
      } else text += p;
    });
    const words = []; let skip = 0;
    for (let w of text.split(" ")) {
      w = w.replace(plainOdd, "");
      if (!w) continue;
      if (w === CUT || /^`/.test(w)) { words.push(w); continue; }
      // a command typed out in plain words: "botctl artifact publish --id 15" goes whole, up to the next small joining word
      if (skip === 0 && /^botctl$/.test(w)) { skip = 7; words.push(CUT); continue; }
      if (skip > 0) { if (STOP.test(w) || /[/\\]/.test(w)) skip = 0; else { skip--; if (/[.!?]$/.test(w)) skip = 0; continue; } }
      if (/^--[A-Za-z][\w-]*$/.test(w)) { words.push(CUT); continue; }
      const n = plainPathName(w);
      const last = words[words.length - 1] || "";
      const labelled = /^\(?(id|ids|commit|hash)$/i.test(last);
      if (n && !/^(~\/|\/)/.test(w.replace(/^[("'“‘]+/, ""))) words.push(n);
      else if (plainId(w, labelled)) { if (labelled) words.pop(); words.push(CUT); }
      else words.push(w);
    }
    out.push(words.join(" "));
  }
  if (fence) out.push(CUT);
  let res = out.join("\n")
    .replace(/\(\s*\u0005\s*\)|\[\s*\u0005\s*\]/g, CUT)   // brackets around a cut part go with it
    .replace(/\(\s*\)|\[\s*\]/g, "")
    .replace(/\u0005(?:[ \t]*[.,;:!?]*[ \t]*\u0005)+/g, CUT) // neighbours share one mark
    .replace(/\u0005[ \t]*[.,;:]+/g, CUT)                   // no doubled punctuation after a mark
    .replace(/[ \t]{2,}/g, " ").replace(/ +\n/g, "\n").replace(/\n{3,}/g, "\n\n")
    .replace(/(\u0005\n+)+(?=\u0005)/g, "").trim();
  if (!res.replace(/\u0005|\s/g, "")) return `${who || "A Bot"} sent technical detail.`;
  return noFold ? res.replace(/\u0005/g, "…") : res;
}
// A Bot's words drawn as chat text: the marks are small quiet buttons, and one "Show full text" at the end shows the message as written.
function mdBot(src, who) {
  const p = plainSrc(src, false, who);
  if (typeof p !== "string" || !(p.includes(CUT) || p.endsWith("sent technical detail."))) return md(typeof p === "string" ? p : src, true);
  const html = md(p, true).replace(/\u0005/g, '<button type="button" class="cut-mark" data-fold aria-label="' + MB.t("Show full text") + '">…</button>');
  return `${html}<details class="tech-fold"><summary>${MB.t("Show full text")}</summary><div class="tech-full">${md(src)}</div></details>`;
}


async function api(method, path, body) {
  const res = await fetch(path, {
    method,
    headers: body ? { "content-type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
  });
  const data = await res.json().catch(() => ({}));
  if (res.status === 401 && data.signin) MB_signedOut();
  if (!res.ok) throw Object.assign(new Error(data.error ? plainApi(path, data.error) : `HTTP ${res.status}`), { status: res.status, code: data.code, args: data.args, keys: data.keys }); // the server's own sentence, in the owner's words (sprint, job); VectoCode's keep "project"
  return data;
}

// State
let me = { name: "" };
// The owner's round face: their photo, or their first letter. Shown beside each of their messages, in the sidebar and in More.
const meFace = (T = 32) => {
  const px = `width:${T}px;height:${T}px;font-size:${Math.round(T * .42)}px`;
  return me.photo
    ? `<span class="you-face" style="${px}" aria-hidden="true"><img src="/api/profile/photo?v=${encodeURIComponent(me.photo)}" alt="" width="${T}" height="${T}" /></span>`
    : `<span class="you-face init" style="${px}" aria-hidden="true">${esc((me.name || "?")[0].toUpperCase())}</span>`;
};
let harnesses = [];
let defaultHarness = "claude";
// AI providers (A2): each one names its harness. Empty on a server without them: the harness pickers stay.
let providers = []; // [{id, label, harness, apiKey, ready, why}]
let defaultProvider = null;
const provById = (id) => providers.find((p) => p.id === id);
// The key a Bot's model list is loaded by: its provider when the server has providers, else its harness.
const provKey = (b) => (b.provider && provById(b.provider) ? b.provider : b.harness);
// OpenRouter and Pi are never offered in the picker, even when a server has them ready.
const aiHidden = (p) => p.id === "openrouter" || p.id === "pi" || p.harness === "pi";
// The AIs a picker shows: the ready ones, and the current one (when it is not hidden).
// The Local model card (it reads "Not ready" until it works) shows here only after one has been set up (an address saved), or when a Bot is already on it. Before that it is reached from Add a plan or key.
const aiShown = (current) => providers.filter((p) => !aiHidden(p) && !(p.local && !p.localSet && p.id !== current));
// The options of a provider picker.
function providerOptions(current) {
  return aiShown(current).map((p) => `<option value="${esc(p.id)}" ${p.id === current ? "selected" : ""} ${p.ready ? "" : "disabled"}>${esc(MB.t(p.label))}${p.ready ? "" : ` ${MB.t("(not set up)")}`}</option>`).join("");
}
const billingWord = (p) => (!p || p.harness === "pi" ? "" : p.apiKey ? "Paid per use with an API key" : "Uses your subscription");
// AI cards (decision 10): "plan" (no extra charge, shares your plan's limits) or "key" (pay per use). Display names only; server ids never change.
const planWord = (s) => String(s || "").replace(/\bsubscription\b/i, "plan").replace(/\bAPI key\b/i, "key").replace(/\bAPI\b/i, "key");
const aiName = (p) => (p.harness === "pi" ? "Pi" : planWord(p.label));
const aiKind = (p) => (p.harness === "pi" || p.local ? "own" : p.apiKey ? "key" : "plan");
const AI_MONEY = { plan: "No extra cost", key: "Pay per use", own: "Uses its own settings" };
// Each AI has its own tile colour (a hue); an unknown one falls back to plan = blue-ish, key = violet-ish.
const AI_HUE = { "claude-sub": 14, "anthropic-api": 14, "chatgpt-sub": 175, "antigravity-sub": 220, deepseek: 235, openrouter: 275, pi: 145 };
const aiHue = (p) => AI_HUE[p.id] ?? (p.apiKey ? 270 : 215);
const TIER_NAME = { smart: "Smartest", balanced: "Balanced", fast: "Fastest" };
// Smartest / Balanced / Fastest from a provider's own model list: by name where the usual tiers exist, else by order. A provider with fewer tiers shows fewer.
// The ChatGPT plan has fixed names: Astra is the smartest, Sol the middle, Terra the fastest. Found by name in its own list.
const CHATGPT_TIERS = [["smart", /astra/i, "Astra 6.2"], ["balanced", /\bsol\b/i, "6.2 Sol"], ["fast", /terra/i, "6.1 Terra"]];
const aiModelLabel = (id, m) => (id === "chatgpt-sub" ? CHATGPT_TIERS.find(([, re]) => re.test(`${m.id} ${m.label} ${(m.aliases || []).join(" ")}`))?.[2] : null) || m.label;
function aiTiers(list, id) {
  if (id === "chatgpt-sub") {
    const fixed = {};
    for (const [k, re, label] of CHATGPT_TIERS) {
      const m = (list || []).find((x) => re.test(`${x.id} ${x.label} ${(x.aliases || []).join(" ")}`));
      if (m) fixed[k] = m;
    }
    return fixed;
  }
  const out = {}, rest = [];
  for (const m of list || []) {
    const n = `${m.id} ${m.label} ${(m.aliases || []).join(" ")}`.toLowerCase();
    if (/fable/.test(n)) continue; // Fable is picked by name under "Exact model"
    const k = /opus|\bpro\b|\bmax\b|large|ultra/.test(n) ? "smart" : /haiku|flash|mini|nano|lite|small|spark/.test(n) ? "fast" : /sonnet|balanced/.test(n) ? "balanced" : null;
    if (k && !out[k]) out[k] = m; else if (!k) rest.push(m);
  }
  for (const k of ["smart", "balanced", "fast"]) if (!out[k] && rest.length && !(k === "fast" && Object.keys(out).length === 0 && rest.length === 1)) out[k] = rest.shift();
  return out;
}
// The picker: one card per AI, then (for the chosen, ready one) the three-way choice and the exact model behind a small link.
// pre is "nb" or "d"; model is the Bot's current model id; exact says whether the model list is open.
const aiSeen = {}; // which picker has already played its one entrance
function aiPicker(pre, current, model, exact, key) {
  const cur = provById(current), enter = aiSeen[pre] !== (key || pre);
  aiSeen[pre] = key || pre;
  const cards = aiShown(current).map((p, i) => {
    const kind = aiKind(p), on = p.id === current;
    const cls = `aic ${kind} ${on ? "on" : ""} ${p.ready ? "" : "off"} ${enter && i < 8 ? "enter" : ""}`, st = `--i:${i};--hue:${aiHue(p)}`;
    const head = `<span class="aic-name">${esc(aiName(p))}</span><span class="aic-money">${esc(p.local && MB.localModels ? MB.localModels.t("free") : AI_MONEY[kind])}</span>`;
    if (p.ready) return `<button type="button" class="${cls}" data-ai="${esc(p.id)}" style="${st}" aria-pressed="${on}">${head}<span class="aic-state">Ready</span></button>`;
    // The current AI, when it has stopped working: shown, but it cannot be picked again until it is back.
    const missing = /isn.t installed/i.test(p.why || "");
    const need = missing ? "Not installed" : p.apiKey ? "Add key" : p.plan && p.signedIn === false ? "Sign in" : "Not ready";
    return missing ? `<div class="${cls}" data-ai-off="${esc(p.id)}" style="${st}" aria-disabled="true">${head}<span class="aic-state">${need}</span></div>` : `<button type="button" class="${cls}" data-ai-setup="${esc(p.id)}" style="${st}">${head}<span class="aic-state">${need}</span></button>`;
  }).join("") + `<button type="button" class="aic add" data-ai-add style="--hue:215"><span class="aic-name">Add a plan or key</span><span class="aic-money">Connect another AI</span></button>`;
  let tiers = "";
  if (cur && cur.ready) {
    const list = modelDone[current];
    if (!list) loadModels(current).then(() => { if (pre === "nb" ? !$("nb").hidden : details.open) pre === "nb" ? renderNewBot() : renderDetails(); });
    else {
      const t = aiTiers(list, current), has = ["smart", "balanced", "fast"].filter((k) => t[k]);
      const at = list.find((m) => (model || "") === m.id || (model && m.aliases?.includes(model)));
      const shown = at || (!model ? t.balanced || t[has[0]] : null); // no model chosen yet: the middle choice shows as the one in use
      tiers = `<div class="aic-tiers" role="group" aria-label="How smart">${has.map((k) => `<button type="button" class="aic-tier ${shown && shown === t[k] ? "on" : ""}" data-ai-tier="${esc(t[k].id)}" aria-pressed="${!!shown && shown === t[k]}">${TIER_NAME[k]}</button>`).join("")}</div>
        <div class="aic-model">${esc(at ? aiModelLabel(current, at) : model || "")} <button type="button" class="aic-exact" data-ai-exact>Exact model</button></div>
        ${exact ? `<select class="aic-pick" id="${pre}-model" aria-label="Exact model"><option value="">Default model</option>${list.map((m) => `<option value="${esc(m.id)}" ${m === at ? "selected" : ""}>${esc(aiModelLabel(current, m))}</option>`).join("")}${model && !at ? `<option value="${esc(model)}" selected>${esc(model)}</option>` : ""}</select>` : ""}`;
    }
  }
  return `<div class="aic-grid" role="group" aria-label="Which AI">${cards}</div>${tiers}`;
}
let bots = [];
const messages = {}; // botId -> array, loaded on first open
const drafts = {}; // botId -> streaming text
let activeId = store.get("activeBot");
let showHidden = false;
let booted = false; // false until the first screen is up; then a change of place plays the arrival motion once
const roles = {}; // botId -> title from its profile ("" when none)
let spent = null; // dollars spent this month, when Usage can say

const bot = (id) => bots.find((b) => b.id === id);
const primary = () => bots.find((b) => b.primary);

// A Bot that is gone leaves nothing behind in the page: every map keyed by a Bot's id forgets it.
// (The maps are declared further down; this runs only after they exist.)
function forgetBot(id) {
  clearTimeout(fxTimer[id]);
  for (const m of [messages, drafts, roles, failed, doneLine, ranAt, runMsg, woke, lastState, taskLists, trails, driveSince, fx, just, burst, fxTimer, failedSends]) delete m[id];
  saveDraft(id, "");
}
// Every live event about a Bot (a new or changed Bot, a deleted Bot, a status change, a message that carries the Bot's unread mark and time)
// that came while a whole-state refresh was waiting for the server. The refresh's answer is a picture from before they came, so load()
// puts them back over it, in the order they came. Made or deleted Bots make it ask again; the rest are only put back.
const botJournals = new Set();
function journalBotEvent(entry) { for (const j of botJournals) j.push(entry); }
// One journaled event applied to the Bots (the same changes the live handler makes), used on top of a refresh's answer.
function replayBotEvent(x) {
  if (x.type === "botDeleted") bots = bots.filter((b) => b.id !== x.id);
  else if (x.type === "bot") { if (bot(x.id)) upsertBot(x.bot); else bots.push(x.bot); }
  else if (x.type === "status") { const b = bot(x.botId); if (b) { b.working = x.working; b.status = plainStatus(x.status); } }
  else if (x.type === "message") { if (x.bot && bot(x.botId)) upsertBot(x.bot); const b = bot(x.botId); if (b) b.lastAt = x.at; }
}
// The same for live messages: while a refresh is fetching the chats, a message that arrives is written to a list that is about to be replaced by an
// older answer. The refresh puts it back (by its id) once a Bot's list is replaced.
const messageJournals = new Set();
function putMessagesBack(list, live) {
  for (const m of live) {
    const i = list.findIndex((x) => x.id === m.id);
    if (i >= 0) list[i] = m;
    else {
      const at = list.findIndex((x) => x.id > m.id);
      if (at < 0) list.push(m); else list.splice(at, 0, m);
    }
  }
  return list;
}

function upsertBot(b) {
  const i = bots.findIndex((x) => x.id === b.id);
  if (i >= 0) bots[i] = { ...bots[i], ...b }; else { bots.push(b); if (booted) woke[b.id] = Date.now(); }
}

// Left column
// What an open Today item needs, in one line. A Bot or a room that needs you says what for.
// Every open item says what it is, in one plain line: "Needs your OK: <what>", "Needs you: <what>". With no words to show, it points at Today.
const NEED_WORDS = { approval: "Needs your OK: {0}", handoff: "Needs your action: {0}", artifact: "Review needed: {0}", login: "Sign-in needed: {0}" };
function needLine(it) {
  const t = String(it?.title || "").trim();
  if (!t) return "Needs you: open Today to see what";
  return (NEED_WORDS[it.kind] || "Needs you: {0}").replace("{0}", t);
}
const needLineHtml = (it) => {
  const t = String(it?.title || "").trim();
  if (!t) return esc(MB.t("Needs you: open Today to see what"));
  return MB.t(NEED_WORDS[it.kind] || "Needs you: {0}", MB.u(t));
};
// This Bot's most urgent open Today item (the order Today uses), if Today is there.
const urgentFor = (b) => { try { return MB.waiting?.ordered?.().find((i) => i.botId === b.id) || null; } catch { return null; } };

// The line under a Bot's name on its cell, and the word for its colour: what it needs (amber), what it is doing
// (its colour), "You're driving" (blue), "Done · $0.18" for a while after a task (green) or, when idle, its job title (quiet).
const doneLine = {}; // botId -> { text, at } set when a task finishes
const DONE_MS = 45000; // "Done" is a moment, not a state: after 45 seconds the Bot shows what it is for again
// The line a Bot's most urgent job (bot.job) gives its cell: the job title, amber when it needs you. A job stopped by the owner, a done one
// and one that has not started give none, so the Bot's own line shows.
// A job whose title is a raw tool request ("!tool Bash {...}") reads as what it does, with no command, on the wall.
const calmTitle = (t) => { const m = /^(.*?)!tool\s+(\S+)/.exec(String(t || "")); return m ? `${m[1]}${toolWords(m[2])}`.trim() : t; };
// A line is [state, plain text, class, html]: the html (when there is one) writes our words and, apart, the Bot's own words (never translated).
const jobTitleHtml = (j) => (/!tool\s/.test(String(j.title || "")) ? esc(calmTitle(j.title)) : MB.u(calmTitle(j.title)));
function jobLine(j) {
  if (!j) return null;
  if (j.status === "needs_you") return ["needs", calmTitle(j.title), undefined, jobTitleHtml(j)];
  if (j.status === "stopped") return j.stopReason === "error" ? ["stopped", `Stopped: ${calmTitle(j.title)}`, undefined, MB.t("Stopped: {0}", jobTitleHtml(j))] : j.stopReason === "owner" ? null : ["paused", "Sprint paused"]; // budget or notes: calm. Its own class, so the cell is not a resting one and the line shows
  if (j.status === "working") return ["working", calmTitle(j.title), undefined, jobTitleHtml(j)];
  if (j.status === "review") return ["working", `Ready to review: ${calmTitle(j.title)}`, undefined, MB.t("Ready to review: {0}", jobTitleHtml(j))];
  return null;
}
// The state of a Bot's cell: the shared Bot state, and a Bot whose job is working counts as working even between runs.
// A Bot whose mood is fail is "failed" whatever else it is doing: the face (Faces.moodOf, through moodOf) decides, and the cell and its line read
// that decision, so the face, the cell and the words never disagree. (needs outranks fail in Faces.moodOf, so a Bot that needs you is never failed.)
const wallState = (b) => {
  const st = MB.botState(b);
  if (st === "needs" || st === "mine") return st;
  if (moodOf(b) === "fail") return "failed";
  return st === "idle" && b.job?.status === "working" ? "working" : st;
};
// What a working Bot says it is doing, in plain words: the server sends "Running: <command>" or "Reading: <path>"; the command or path stays in Activity, never on the wall or in the chat.
const PLAIN_VERB = { Running: "Working on a task", Reading: "Reading files", Editing: "Editing files", Searching: "Searching", Browsing: "Browsing the web" };
function plainStatus(s) {
  s = String(s || "").trim();
  const i = s.indexOf(":");
  if (i < 0) return s;
  const v = s.slice(0, i);
  return PLAIN_VERB[v] || v;
}
function statusLine(b, st) {
  if (st === "mine") return ["mine", "You're driving"];
  const jl = jobLine(b.job);
  if (st === "needs") return b.job?.status === "needs_you" ? jl : ["needs", needLine(urgentFor(b)), undefined, needLineHtml(urgentFor(b))];
  // A fail mood: a job stopped with an error names its job ("Stopped: <title>", also red); any other fail is "Last run failed".
  if (st === "failed") return jl && jl[0] === "stopped" ? jl : ["failed", "Last run failed"];
  if (st === "working") return jl && jl[0] !== "paused" ? jl : ["working", `${b.status || "Working"}…`];
  const d = doneLine[b.id];
  if (d && Date.now() - d.at < DONE_MS) return ["done", d.text];
  if (jl) return jl;
  // A resting Bot shows the newest thing said in its chat (the Chats list); until its thread has loaded, what the Bot is for.
  const lm = lastMessageOf(b.id);
  return lm ? ["idle", (lm.role === "user" ? "You: " : "") + lm.text, "say", lm.role === "user" ? MB.t("You: {0}", MB.u(lm.text)) : MB.u(lm.text)] : ["idle", roles[b.id] || "Idle", undefined, roles[b.id] ? MB.u(stockRole(roles[b.id])) : undefined]; // the stock starter roles read in Spanish; a role the owner wrote is kept
}

// ---- Moments: a face state that lasts a little while, then the Bot goes back to what it is doing ----
// eureka (you answered its card), listening (you type to it), thinking (you sent, no reply yet). Success after a run comes from ranAt.
// A moment swaps the live faces of that one Bot in place; nothing else is redrawn, so nothing replays.
const fx = {}, fxTimer = {}, just = {}, burst = {}, failed = {};
const ranAt = {}; // botId -> when its last run ended (a live change only), for the success beat
const runMsg = {}; // botId -> the newest Bot message that came live since its run started: what THIS run said (finished() reads only this)
// The owner pressed Stop: the server ends the run with an error message "Stopped." that it marks as a stop (`stopped: true`, runner.rs
// `say_stopped`). That is never a failure: no fail face, the cell goes idle. The page goes by the mark, never by the words, so a real
// failure whose text reads "Stopped" stays a failure. The one helper that knows.
const stoppedByOwner = (m) => !!m && !!m.error && m.stopped === true;
const isFailure = (m) => !!m && !!m.error && !stoppedByOwner(m);
// The newest thing said in a Bot's chat (either side), as plain text, for the Chats list on the left. null until the thread has loaded.
const lastMessageOf = (id) => {
  const l = messages[id] || [];
  for (let i = l.length - 1; i >= 0; i--) {
    const m = l[i];
    if ((m.role !== "bot" && m.role !== "user") || m.held || (m.role === "bot" && !m.question && TOOL_LINE.test(String(m.text || "").trim()))) continue;
    // A reply to a selection starts with the quoted lines ("Replying to Anchor: ..."): the list shows what was said, not the quote (quote.js).
    const said = m.role === "user" && m.kind ? String(m.text || "").split("\n")[0] : m.role === "user" && MB.quote ? MB.quote.split(String(m.text || "")).rest : m.role === "bot" ? plainSrc(String(m.text || ""), true) : m.text;
    const t = String(said || "").replace(/```[\s\S]*?```/g, " ").replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/^\s{0,3}(#{1,6}|>)\s+/gm, "").replace(/[*`~]/g, "").replace(/\s+/g, " ").trim();
    if (!t) continue;
    return { role: m.role, text: t.length > 90 ? `${t.slice(0, 87)}…` : t, at: m.at || 0, error: !!m.error };
  }
  return null;
};
const lastBotMsg = (id) => { const l = messages[id] || []; for (let i = l.length - 1; i >= 0; i--) if (l[i].role === "bot") return l[i]; return null; };
// When a Bot last did something: its last message, a live change, a visit by the owner, or its creation (the server's createdAt).
// null while its thread has not loaded and nothing else is known (unknown, so not asleep). A Bot that never had a message counts from the
// day it was made, so it sleeps after 12 quiet hours like the others.
const woke = {}; // botId -> a Bot whose chat the owner opened: awake from then
const lastActive = (b) => {
  const l = messages[b.id];
  if (!l && !b.lastAt && !woke[b.id] && !b.createdAt) return null;
  return Math.max(b.lastAt || 0, b.createdAt || 0, l && l.length ? l[l.length - 1].at || 0 : 0, woke[b.id] || 0);
};
// The one place a job is turned into what Faces.moodOf reads. A job comes from bot.job (the Bot's most urgent job) or from a job row
// or the job page (the same fields). The order and the times live in Faces.moodOf; nothing here ranks or times anything.
// The job goes straight through: Faces.moodOf owns the rules (a stop is a failure only with stopReason "error"; the owner, the budget
// and the notes limit are calm; queued has no mood).
function jobEntry(j) {
  if (!j) return null;
  return { status: j.status, stopReason: j.stopReason ?? undefined, planning: !!j.planning, progressAt: j.progressAt ?? undefined, finishedAt: j.finishedAt ?? undefined };
}
// A Bot's mood. The rules (order and times) live in Faces.moodOf; this only turns what the web knows about the Bot into
// the list of job-like objects it reads: what the chat shows (cards, a run, the last finish, a failed run), then bot.job.
function moodOf(b) {
  const jobs = [], f = fx[b.id];
  if (MB.botState(b) === "needs") jobs.push({ status: "needs" });
  else if (b.working) jobs.push({ status: "working" });
  else if (f === "thinking") jobs.push({ status: "working", planning: true }); // between your send and its first sign of life
  if (ranAt[b.id]) jobs.push({ status: "done", finishedAt: ranAt[b.id] });
  if (failed[b.id]) jobs.push({ status: "failed" });
  const j = jobEntry(b.job);
  if (j) jobs.push(j);
  return Faces.moodOf(jobs, { typing: f === "listening", lastActivityAt: lastActive(b) });
}
// The mood of one job on its own (a job row, the job page head): the same mapping and the same rules.
// A server sentence in the owner's words: the server says "room" and "piece" in a few error messages; the owner reads "sprint" and "job".
// Used on the server's own error sentences: in api() above, and on an error toast (never on a plain toast: a Bot's own words keep "room" and "piece").
// "project" is NOT changed here: in VectoCode the word is "project" (and the Spanish lines are keyed on it). Only api() turns an older
// Sprints sentence that still says "project" into "sprint", and never for a VectoCode route (/api/vc/...).
const swap = (s, re, to) => String(s ?? "").replace(re, (m, w, pl) => {
  const t = to(w) + pl;
  return m[0] === m[0].toUpperCase() ? t[0].toUpperCase() + t.slice(1) : t;
});
const plain = (s) => swap(s, /\b(room|piece)(s?)\b/gi, (w) => (w.toLowerCase() === "piece" ? "job" : "sprint"));
const plainApi = (path, s) => (String(path).startsWith("/api/vc/") ? plain(s) : swap(plain(s), /\b(project)(s?)\b/gi, () => "sprint"));
const jobMood = (j) => { const e = jobEntry(j); return Faces.moodOf(e ? [e] : [], {}); };
// The one web-only moment: eureka for 1.5 s on the Bot whose card you just answered.
const faceState = (b) => (fx[b.id] === "eureka" ? "eureka" : moodOf(b));
// A Bot that needs you AND is still busy (a run going, a job working, or just sent a message and thinking): the needs-you card or cell
// carries a small "working" mark so "what is moving" is not lost. Same signal the wall uses for working. Only a Needs-you Bot gets it
// (a plain working Bot already shows in Working now). The face is the working one; no glow, no light, no loop of its own.
const isBusy = (b) => !!b.working || b.job?.status === "working" || fx[b.id] === "thinking";
const workMark = (b) => (MB.botState(b) === "needs" && isBusy(b) ? `<span class="wk-mark" title="Still working"><i class="wk-dot" aria-hidden="true"></i><span>working</span></span>` : "");
function swapFaces(id) {
  const b = bot(id);
  if (!b) return;
  for (const el of document.querySelectorAll(`.fw[data-bot="${id}"]`)) {
    if (el.closest(".still")) continue;
    const t = document.createElement("template");
    t.innerHTML = faceHtml(b, +el.dataset.t, faceState(b), { big: !el.classList.contains("in-list") }).trim(); // keep the face's own options (a big one stays big)
    el.replaceWith(t.content.firstElementChild);
  }
}
function moment(id, state, ms) {
  fx[id] = state;
  clearTimeout(fxTimer[id]);
  if (ms) fxTimer[id] = setTimeout(() => endMoment(id, state), ms);
  swapFaces(id);
}
function endMoment(id, state) {
  if (fx[id] !== state) return;
  delete fx[id];
  clearTimeout(fxTimer[id]);
  swapFaces(id);
}
// A class on the page for a moment lets CSS play one-time motion: boot (first load), swap (a new place), cheer, wave.
function pulse(name, ms) {
  const c = document.body.classList;
  c.remove(name); void document.body.offsetWidth; c.add(name);
  clearTimeout(pulse[name]); pulse[name] = setTimeout(() => c.remove(name), ms);
}
// The system asks for less motion. Calm (Settings, You: Motion) asks the same of this page: reduced() is true for either.
// Only the arrival pulses (boot, swap) still run in Calm: there CSS turns them into a short fade.
const sysReduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const reduced = () => sysReduced() || document.documentElement.getAttribute("data-motion") === "calm";
// Loops rest while the tab is hidden (CSS pauses them on html.hidden-tab).
const hiddenTab = () => document.documentElement.classList.toggle("hidden-tab", document.hidden);
document.addEventListener("visibilitychange", hiddenTab);
hiddenTab();
// A window left in the background can miss "finished" or "answered" signals, so a Bot looks busy or waiting for minutes. Coming back after
// half a minute away, the page asks the server again what is true.
let hiddenSince = 0;
document.addEventListener("visibilitychange", () => {
  if (document.hidden) { hiddenSince = Date.now(); return; }
  if (!hiddenSince || Date.now() - hiddenSince < 30000) return;
  hiddenSince = 0;
  load(true).then(() => { MB._emit({ type: "resync" }); loadWaiting(); }).catch(() => {});
});

// What happens when the state of a Bot changes (a live event moved it): it finished a task, or started needing you.
const lastState = {};
function trackFx() {
  for (const b of bots) {
    const st = MB.botState(b), was = lastState[b.id];
    lastState[b.id] = st;
    if (!was || was === st) continue;
    if (was === "working" && (st === "idle" || st === "needs")) finished(b.id);
    if (st === "working" && fx[b.id] === "thinking") endMoment(b.id, "thinking");
  }
}
// A Bot's run ended (a live change, never first load): if its newest Bot message is an error it shows fail until you look
// or write; otherwise success for 8 s, a burst of blocks on its cell, the quilt blinks. Once per finish.
function finished(id) {
  if (burst[id]) return;
  const last = runMsg[id]; // this run's own message: an older failure the owner has seen is not this run's
  if (last?.error) { // stopped or failed: the old "Done" line and success beat go; only a real failure shows fail
    delete doneLine[id]; delete ranAt[id];
    if (isFailure(last)) failed[id] = true;
    swapFaces(id); renderSidebar();
    return;
  }
  burst[id] = true;
  setTimeout(() => { delete burst[id]; paintBurst(id, false); }, reduced() ? 3000 : 1100); // the still check stays a little longer than the burst
  ranAt[id] = Date.now();
  swapFaces(id);
  setTimeout(() => { if (Date.now() - ranAt[id] >= 7900) swapFaces(id); }, 8050); // success ends at 8 s: back to what it is doing
  paintBurst(id, true);
  if (!reduced()) pulse("cheer", 1000);
}
const BURST = `<span class="burst" aria-hidden="true">${Array.from({ length: 12 }, (_, k) => `<i style="--a:${k * 30 + (k % 2) * 11}deg;--r:${46 + (k % 3) * 16}px;animation-delay:${(k % 4) * 25}ms"></i>`).join("")}</span>`;
// Calm (or reduced motion): a still green check on the cell instead of the burst.
const DONE_CHECK = `<span class="burst-check" aria-hidden="true"><svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg></span>`;
const burstHtml = () => (reduced() ? DONE_CHECK : BURST);
function paintBurst(id, on) {
  for (const c of document.querySelectorAll(`.cell[data-id="${id}"]`)) {
    c.querySelector(".burst, .burst-check")?.remove();
    if (on) c.insertAdjacentHTML("afterbegin", burstHtml());
  }
}

// A Bot's cell on the wall. The main Bot is a wide cell, Bots that need you or work are tall. A resting Bot keeps its tall coloured
// cell (face, name, what it is for) while the wall has room, as in the approved Blocks look; on a crowded wall (more than ROOMY Bots
// beside the main one) resting Bots fold into short cells so the busy ones stay in view. A hidden Bot is always short.
const ROOMY = 6;
const crowded = () => bots.filter((b) => !b.primary && !b.hidden).length > ROOMY;
const isRest = (b, st, line) => line[0] === "failed" ? false : (st === "idle" && b.hidden) || (st === "idle" && line[0] === "idle" && (crowded() || !MB.narrow()));
// A Bot made for a Sprint that is not kept (pending) shows a quiet "Sprint Bot" tag: text only, no colour, no motion.
const isSprintBot = (b) => !!b.sprintId && b.sprintChoice !== "kept";
const SPRINT_TAG = '<span class="sb-tag">Sprint Bot</span>';
function cellItem(b, i) {
  const st = wallState(b), line = statusLine(b, st), narrow = MB.narrow();
  // Laptop: every Bot is one fixed-height row (face, name, one plain status line), whatever it is doing, so rows never grow, move or crowd the groups below.
  const lrow = true;
  const rest = !b.primary && isRest(b, st, line);
  const T = lrow ? (narrow ? 40 : 34) : b.primary ? 60 : rest ? 44 : 64;
  const active = b.id === activeId && !MB.state.view, unread = !!b.unread && b.id !== activeId;
  const badges = MB._botBadges(b);
  const cls = `bot-row cell s-${st === "idle" && line[0] === "done" ? "done" : st} ${!lrow && (b.primary || line[0] === "failed") ? "wide" : ""} ${rest ? "rest" : ""} ${lrow ? "lrow" : ""} ${active ? "on active" : ""} ${unread ? "unread" : ""} ${just[b.id] ? "just" : ""} ${line[0] === "stopped" ? "job-stopped" : ""}`;
  const wk = st === "needs" ? workMark(b) : "";
  const key = [cls, b.name, b.color, b.shape, temperOf(b), faceState(b), line.join("|"), T, badges, wk ? "wk" : "", isSprintBot(b)].join("\u0001");
  const html = () => `<button class="${cls}" data-id="${esc(b.id)}" style="${pokeVars(b)};--i:${i}" title="${esc(b.name)}">${burst[b.id] ? burstHtml() : ""}${faceHtml(b, T, faceState(b), { still: false })}<span class="meta"><span class="name"><span class="ell">${esc(b.name)}</span>${b.primary ? STAR : ""}</span><span class="preview ${line[0]}${line[2] ? " ch-last" : ""}">${line[3] ?? esc(line[1])}</span>${isSprintBot(b) ? SPRINT_TAG : ""}${wk}</span>${badges}</button>`;
  return { id: b.id, key, html };
}

// Paint a list of cells without touching the ones that did not change, so a face keeps its own rhythm and nothing replays.
function paintRows(host, items) {
  const have = new Map([...host.children].map((el) => [el.dataset.id, el]));
  const focus = host.contains(document.activeElement) ? document.activeElement.dataset.id : null;
  let prev = null;
  for (const { id, key, html } of items) {
    let el = have.get(id);
    if (!el || el._key !== key) {
      const t = document.createElement("template");
      t.innerHTML = html().trim();
      const next = t.content.firstElementChild;
      next._key = key;
      // A changed cell leaves its old place and takes its new one at once (no half-second in the wrong order).
      if (el) el.remove();
      host.insertBefore(next, prev ? prev.nextSibling : host.firstChild);
      el = next;
    } else if (prev ? el.previousElementSibling !== prev : host.firstElementChild !== el) host.insertBefore(el, prev ? prev.nextSibling : host.firstChild);
    have.delete(id);
    prev = el;
  }
  for (const el of have.values()) el.remove();
  if (focus && !host.contains(document.activeElement)) host.querySelector(`[data-id="${focus}"]`)?.focus({ preventScroll: true });
}

// Order on the wall: the main Bot first (its own wide cell), then Bots that need you, Bots that are working, the rest.
// The left bar is redrawn on every Bot event, so it writes only what changed: a write of the same value still makes the browser measure the whole bar again.
const setText = (el, s) => { if (el.textContent !== s) el.textContent = s; };
const setAttr = (el, n, v) => { if (el.getAttribute(n) !== v) el.setAttribute(n, v); };
const setHtml = (el, h) => { if (el._h !== h) { el._h = h; el.innerHTML = h; } };
const tier = (b) => { const st = wallState(b); return st === "needs" ? 0 : st === "failed" ? 0.5 : st === "working" || st === "mine" ? 1 : 2; };
function renderSidebar() {
  trackFx();
  const p = primary(), pe = $("primary-bot");
  const one = p ? cellItem(p, 0) : null;
  if (!one) { pe._key = ""; pe.hidden = true; pe.innerHTML = ""; }
  else if (pe._key !== one.key) {
    const focused = document.activeElement === pe;
    const t = document.createElement("template");
    t.innerHTML = one.html().trim();
    const src = t.content.firstElementChild;
    pe._key = one.key;
    pe.className = src.className;
    pe.setAttribute("style", src.getAttribute("style"));
    pe.dataset.id = p.id;
    pe.title = p.name;
    pe.innerHTML = src.innerHTML;
    if (focused) pe.focus({ preventScroll: true });
  }
  if (one) pe.hidden = false;

  const pinRank = (b) => (MB.pins ? MB.pins.rank("bot", b.id) : 0); // a pinned chat sits at the top of the list, below the main Bot
  const rows = (hidden) => bots.filter((b) => !b.primary && !!b.hidden === hidden)
    .sort((a, b) => (hidden ? 0 : pinRank(a) - pinRank(b)) || tier(a) - tier(b) || MB._botRank(b) - MB._botRank(a)); // stable: equal ranks keep their order
  const items = (list, from) => list.map((b, k) => cellItem(b, from + k));
  paintRows($("bot-list"), items(rows(false), 1));
  const hid = rows(true);
  $("hidden-btn").hidden = !hid.length;
  setAttr($("hidden-btn"), "aria-expanded", String(showHidden && hid.length > 0));
  setText($("hidden-count"), `· ${hid.length}`);
  paintRows($("hidden-list"), showHidden ? items(hid, 1) : []);

  setText($("me-name"), me.name);
  const av = meFace(34);
  if ($("me-avatar")._f !== av) { $("me-avatar")._f = av; $("me-avatar").innerHTML = av; }
  const q = quiltHtml();
  for (const id of ["sb-quilt", "pb-quilt"]) if ($(id)._q !== q) { $(id)._q = q; $(id).innerHTML = q; }
  renderNav();
  for (const fn of MB._sideParts) try { fn(); } catch (err) { console.error(err); }
  wallEdges();
}
// On a laptop the Bots scroll inside #wall-box (see .wall-box). A Bot that needs you or works and is out of sight gets a small sign at the
// edge it is past ("2 need you below"); pressing it brings the first one into view. The box also fades at the bottom while there is more.
function wallEdges() {
  const box = $("wall-box");
  if (!box) return;
  const v = box.getBoundingClientRect(), scrolls = box.scrollHeight > box.clientHeight + 1;
  box.classList.toggle("more", scrolls && box.scrollTop + box.clientHeight < box.scrollHeight - 2);
  const out = { up: [], down: [] };
  if (scrolls) for (const c of box.querySelectorAll(".cell.s-needs, .cell.s-working")) {
    const r = c.getBoundingClientRect();
    if (r.bottom <= v.top + 4) out.up.push(c); else if (r.top >= v.bottom - 4) out.down.push(c);
  }
  for (const dir of ["up", "down"]) {
    const el = $(`wall-${dir}`), list = out[dir], needs = list.filter((c) => c.classList.contains("s-needs")), n = needs.length ? needs : list;
    el.hidden = !n.length;
    if (!n.length) continue;
    const what = needs.length ? (n.length === 1 ? "needs you" : "need you") : "working", full = MB.t(`{0} ${what} ${dir === "up" ? "above" : "below"}`, n.length);
    el.className = `mb-chip wall-pill ${needs.length ? "warn" : ""}`;
    el.innerHTML = `<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="${dir === "up" ? "M6 15l6-6 6 6" : "M6 9l6 6 6-6"}"/></svg><span>${MB.t(`{0} ${what}`, n.length)}</span>`;
    el.setAttribute("aria-label", full);
    el.title = full;
    el._to = dir === "up" ? n[n.length - 1] : n[0];
  }
}
$("wall-box").addEventListener("scroll", wallEdges, { passive: true });
addEventListener("resize", wallEdges);
for (const id of ["wall-up", "wall-down"]) $(id).addEventListener("click", (e) => e.currentTarget._to?.scrollIntoView({ block: "nearest", behavior: reduced() ? "auto" : "smooth" }));
// The brand quilt: four small squares in the colours of the first Bots (amber when something needs you).
// The VectoBots logo (the Quilt: four squares, one with eyes) on its dark tile. The same drawing as the app icon.
function quiltHtml() {
  return `<svg viewBox="0 0 512 512" aria-hidden="true"><rect width="512" height="512" rx="116" fill="#141518"/><rect x="66" y="100" width="174" height="174" rx="45" fill="#4f8cff"/><g transform="translate(284 52) rotate(10 87 87)"><rect width="174" height="174" rx="45" fill="#ec4899"/><circle cx="52" cy="82" r="32" fill="#fff"/><circle cx="61" cy="73" r="16" fill="#141518"/><circle cx="122" cy="82" r="32" fill="#fff"/><circle cx="131" cy="73" r="16" fill="#141518"/></g><rect x="66" y="286" width="174" height="174" rx="45" fill="#3fbf6f"/><rect x="266" y="286" width="174" height="174" rx="45" fill="#8b5cf6"/></svg>`;
}

// A Bot's job title. Cached here, so the left column never asks per paint. Fetched once per Bot, and again when its profile changes.
async function loadRole(id) {
  const was = roles[id];
  roles[id] ??= "";
  try { roles[id] = (await api("GET", `/api/bots/${id}/profile`)).title || ""; } catch { /* no lane module */ }
  renderPill();
  if (roles[id] !== was) renderSidebar();
}

// The month's spend, from Usage. The footer shows it only at 80 % of the limit or more ("$144 of $180").
async function loadSpend() {
  const el = $("me-spend");
  try {
    const u = await api("GET", "/api/usage");
    spent = typeof u.spentUsd === "number" ? u.spentUsd : null;
    const limit = typeof u.limitUsd === "number" ? u.limitUsd : 0;
    const money = (x) => `$${x >= 100 ? Math.round(x) : x.toFixed(2).replace(/\.00$/, "")}`;
    const near = spent != null && limit > 0 && spent >= limit * 0.8;
    el.hidden = !near;
    if (near) el.textContent = `${money(spent)} of ${money(limit)}`;
  } catch { el.hidden = true; }
}

// A Bot's chat from the server. A message that comes on the live line while the answer is on its way is put back over it (the answer
// is older than the message). Without this a chat that is opened, or fetched in the background, at that moment loses the message
// until the next reload: the live line finds no list to add it to, and the list that then arrives was made before it.
async function fetchThread(id) {
  const live = [];
  messageJournals.add(live);
  try {
    const list = await api("GET", `/api/bots/${id}/messages`);
    return putMessagesBack(list, live.filter((m) => m.botId === id));
  } finally { messageJournals.delete(live); }
}

// Fetch the other Bots' threads once, so a waiting handoff on any Bot is known.
function prefetchThreads() {
  for (const b of bots) {
    if (roles[b.id] === undefined) loadRole(b.id); // the box shows each Bot's role
    if (messages[b.id]) continue;
    fetchThread(b.id).then((l) => { messages[b.id] ??= l; if (b.unread && b.id !== activeId && isFailure(lastBotMsg(b.id))) failed[b.id] = true; renderSidebar(); }).catch(() => {});
  }
}

// Chat
// Copy shows a check for a second, so you know it worked. The chat may redraw meanwhile, so the button is found again by its message.
function copyTick(btn) {
  const row = btn.closest(".msg-row"), id = row?.dataset.id;
  const paint = (on) => {
    const b = id ? document.querySelector(`#messages .msg-row[data-id="${id}"] [data-act="copy"]`) : btn;
    if (!b) return;
    b.classList.toggle("copied", on);
    b.title = b.ariaLabel = on ? "Copied" : "Copy";
  };
  paint(true);
  setTimeout(() => paint(false), 1000);
  const live = $("sr-live"); if (live) live.textContent = "Copied";
}
// A failed Bot reply that is the last thing in the chat gets "Try again": it sends your last message again, and the new answer lands under the failed one.
const canRetry = (m) => isFailure(m) && lastBotMsg(m.botId) === m && !bot(m.botId)?.working && !(messages[m.botId] || []).slice((messages[m.botId] || []).indexOf(m) + 1).some((x) => x.role === "user") && !!lastUserText(m);
// A plain line that stands for a longer request (a review, a comment, a file) has a kind: resending its words would lose the request, so there is no "Try again" for it.
// The run a failed reply belongs to: walk back to the message that started it. Only an owner's own message counts; a card answer, routine or note in between means no Try again.
const lastUserRow = (m) => { const l = messages[m.botId] || []; for (let i = l.indexOf(m) - 1; i >= 0; i--) { const r = l[i].role; if (r === "user") return l[i].kind === "info" ? null : l[i]; if (r !== "bot") return null; } return null; };
const lastUserText = (m) => { const u = lastUserRow(m); return u ? u.text : ""; };
const actionsFor = (m) => `<div class="actions">${MB.reactions ? MB.reactions.chips(m) : ""}${canRetry(m) ? `<button type="button" class="retry" title="Try again" aria-label="Try again" data-act="retry"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.6-5.9M20 4v4.5h-4.5"/></svg><span>Try again</span></button>` : ""}
  ${MB.quote ? MB.quote.replyButton() : ""}${MB.revisions ? MB.revisions.botButtons(m) : ""}<button title="Copy" aria-label="Copy" data-act="copy"><svg viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/></svg></button>
  <button title="Read aloud" aria-label="Read aloud" data-act="speak"><svg viewBox="0 0 24 24"><path d="M11 5 6 9H3v6h3l5 4z"/><path class="wave1" d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path class="wave2" d="M18.5 7a7 7 0 0 1 0 10"/><rect class="stopsq" x="14.5" y="8.5" width="7" height="7" rx="1"/></svg></button>
  <button title="React" aria-label="Add a reaction" data-act="react"><svg viewBox="0 0 24 24"><circle cx="11" cy="12" r="8"/><path d="M8 14c.8 1.2 1.9 1.8 3 1.8s2.2-.6 3-1.8"/><path d="M9 9.5h.01M13 9.5h.01"/><path d="M19 3v4M17 5h4"/></svg></button>
</div>`;

// The owner's clock. Every time the page shows is written in the time zone from Settings (Mexico City until Settings is read), never in the
// server's zone and never in the browser's, so Today, Costs, the chat and Routines show the same moment the same way.
let ownerZone = "America/Mexico_City";
const zoneFmt = (opts, ms) => new Intl.DateTimeFormat((window.MBI18N ? MBI18N.locale : "en-US"), { timeZone: ownerZone, ...opts }).format(ms);
function zoneParts(ms) {
  const o = {};
  for (const p of new Intl.DateTimeFormat("en-US", { timeZone: ownerZone, year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric", second: "numeric", hourCycle: "h23" }).formatToParts(ms)) o[p.type] = +p.value;
  return o;
}
const zoneDayNo = (ms) => { const p = zoneParts(ms); return Math.floor(Date.UTC(p.year, p.month - 1, p.day) / 86400000); };
// Whole days from the owner's today back to the day of ts (0 today, 1 yesterday, -1 tomorrow).
const daysAgo = (ts) => zoneDayNo(Date.now()) - zoneDayNo(ts);
// The owner's zone as minutes east of UTC at this moment (the number the server wants as offset=).
const tzMinutes = (ms = Date.now()) => { const p = zoneParts(ms); return Math.round((Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute, p.second) - Math.floor(ms / 1000) * 1000) / 60000); };
const clockTime = (ts) => zoneFmt({ hour: "numeric", minute: "2-digit" }, ts);
async function loadZone() {
  try {
    const z = (await api("GET", "/api/settings")).timezone;
    if (z && z !== ownerZone) { new Intl.DateTimeFormat("en-US", { timeZone: z }); ownerZone = z; return true; }
  } catch { /* an unknown zone or no answer: the last good one stays */ }
  return false;
}
function when(ts) {
  const diff = daysAgo(ts);
  const time = clockTime(ts);
  if (diff === 0) return `Today ${time}`;
  if (diff === 1) return `Yesterday ${time}`;
  return `${zoneFmt({ month: "short", day: "numeric" }, ts)} ${time}`;
}

// ---- Work done: what a finished task cost and how long it took (used by the chat, Today and the Work done page) ----
// "$0.48"; under a cent reads "under $0.01"; nothing when no cost is known.
function money(x) {
  if (x == null || !isFinite(x)) return "";
  if (x > 0 && x < 0.005) return MB.t("under $0.01");
  return `$${x >= 100 ? Math.round(x).toLocaleString((window.MBI18N ? MBI18N.locale : "en-US")) : x.toFixed(2)}`;
}
// "45 s", "2 min", "1 h 5 min"; under a second reads "under 1 s".
function duration(ms) {
  if (ms == null || !isFinite(ms)) return "";
  const s = Math.round(ms / 1000);
  if (s < 1) return MB.t("under 1 s");
  if (s < 60) return `${s} s`;
  const min = Math.round(s / 60);
  if (min < 60) return `${min} min`;
  return `${Math.floor(min / 60)} h${min % 60 ? ` ${min % 60} min` : ""}`;
}
// The cost as shown beside a task: the amount, "plan" when the AI plan covered it, or nothing.
const costWord = (t) => (t.costUsd != null && t.costUsd > 0 ? money(t.costUsd) : t.plan ? "plan" : "");
// A tool's name in plain words, the one place the page writes "Used ...". A built-in tool reads as what it does ("Working on a task",
// "Reading files"), never its own name. `mcp__calendar__respond_to_event` reads "Used Calendar: respond to event" (the server's tool_words says it
// the same way); any other name loses its `mcp` and its underscores. The raw name is never shown; a name with nothing readable in it reads "Working on a task".
const BUILTIN_WORDS = { Bash: "Working on a task", Read: "Reading files", Write: "Editing files", Edit: "Editing files", MultiEdit: "Editing files", NotebookEdit: "Editing files", Glob: "Searching", Grep: "Searching", WebFetch: "Browsing the web", WebSearch: "Browsing the web", Task: "Asking a helper", Agent: "Asking a helper", TodoWrite: "Planning the work", Skill: "Using a skill" };
function toolWords(name) {
  const raw = String(name || "").trim();
  if (Object.prototype.hasOwnProperty.call(BUILTIN_WORDS, raw)) return BUILTIN_WORDS[raw];
  const cap = (x) => x.charAt(0).toUpperCase() + x.slice(1);
  const m = /^mcp__(.+?)__(.+)$/.exec(raw);
  if (m) {
    const service = m[1].replace(/_+/g, " ").trim(), what = m[2].replace(/__/g, " ").replace(/_+/g, " ").trim();
    if (/[A-Za-z0-9]/.test(service) && /[A-Za-z0-9]/.test(what)) return `Used ${cap(service)}: ${what}`;
  }
  const plain = raw.replace(/^mcp_*/i, "").replace(/_+/g, " ").replace(/\s+/g, " ").trim();
  return /[A-Za-z0-9]/.test(plain) ? `Used ${plain}` : "Working on a task";
}
// What a task reads as: its title, or for folded routine runs "Inbox check ran 3 times, nothing new".
// A raw command or server path must never reach a row: it reads as a plain "A task" (or the job's own title).
const COMMANDISH = /^\s*(?:\/|~\/|\.\.?\/)|\/home\/|botctl/i;
function taskTitle(t) {
  const out = taskTitleRaw(t);
  return COMMANDISH.test(out) ? (t.jobTitle && !COMMANDISH.test(t.jobTitle) ? t.jobTitle : "A task") : out;
}
// Plain words for the two raw texts that reach rows: a spending-limit command and a board review summary.
function plainTitle(raw) {
  const s = String(raw);
  if (/^\s*!limits\b/i.test(s)) return "Changed spending limits";
  if (window.MBI18N && MBI18N.lang === "es" && /^You left /.test(s)) { const first = s.split("\n")[0]; const out = MBI18N.tr(first); if (out !== first) return out; } // the app's own "You left N comments" card, first line only
  const m = /^\s*(\S+) left (a|\d+) comments?(?:\s+on\s+(?:"([^"\n]+)"|([^\n(:\[.]+?))\s*(?:[(:\[.\n]|$))?/.exec(s);
  if (m) {
    const one = m[2] === "a" || m[2] === "1", board = (m[3] || m[4] || "").trim();
    if (one) return board ? MB.t("{0} left a comment on {1}", m[1], board) : MB.t("{0} left a comment", m[1]);
    return board ? MB.t("{0} left {1} comments on {2}", m[1], m[2], board) : MB.t("{0} left {1} comments", m[1], m[2]);
  }
  // The plain card the app writes when you decide on a Board: read in Spanish, first line only (the comments under it are yours).
  const d = window.MBI18N && MBI18N.lang === "es" ? /^(You (?:approved|asked for changes on|said no to|left) [^\n]*)([\s\S]*)$/.exec(s) : null;
  if (d) return MBI18N.tr(d[1]) + d[2];
  return s;
}
function taskTitleRaw(t) {
  if (!t.nothing) {
    // A raw tool request reads as what it does.
    const tool = /^!tool\s+(\S+)\s*([\s\S]*)$/.exec(t.title || "");
    if (!tool) return plainTitle(t.title || "");
    const cmd = /"command"\s*:\s*"((?:[^"\\]|\\.)*)/.exec(tool[2]);
    return cmd ? `Ran a command: ${cmd[1].replace(/\\(.)/g, "$1")}` : toolWords(tool[1]);
  }
  const name = String(t.title || "").split(": ")[0] || "A routine";
  return `${name} ran${(t.count || 1) > 1 ? ` ${t.count} times` : ""}, nothing new`;
}

// Tasks per Bot for the open chat: loaded when a chat opens and again when the Bot finishes something.
const taskLists = {};
// "I'll remember" lines (what a Bot saved to its profile while working) and Sprint finish cards, per Bot.
const savedLines = {}, sprintCards = {};
async function loadTasks(id) {
  let changed = false;
  loadToolSteps(id);
  try {
    const r = await api("GET", `/api/tasks?bot=${encodeURIComponent(id)}&limit=100&offset=${tzMinutes()}`);
    const next = Array.isArray(r.items) ? r.items : [];
    if (JSON.stringify(next) !== JSON.stringify(taskLists[id] || null)) { taskLists[id] = next; changed = true; }
  } catch { taskLists[id] ||= []; }
  if (!bots.some((b) => b.id === id)) return; // a Bot that is gone has no saved lines to ask for
  try {
    const sv = await api("GET", `/api/memory/saved/${encodeURIComponent(id)}`);
    if (Array.isArray(sv) && JSON.stringify(sv) !== JSON.stringify(savedLines[id] || null)) { savedLines[id] = sv; changed = true; }
  } catch { /* no chip this time */ }
  try {
    const sc = await loadSprintCards(id);
    if (JSON.stringify(sc) !== JSON.stringify(sprintCards[id] || null)) { sprintCards[id] = sc; changed = true; }
  } catch { /* no Sprint card this time */ }
  if (changed && activeId === id && !MB.state.view) renderChat(true);
}
// A message that starts a task (everything the Bot did until the next one belongs to that task).
const STARTS = new Set(["user", "routine", "room", "huddle", "group", "peer", "reply"]);
// Index of the last message of each finished task -> its one quiet line.
// A reply belongs to the task that was running when it was saved (Bots take one message at a time, so the times
// do not overlap). That keeps each line under its own task's reply when you write twice before an answer,
// or when room notes are answered in between. A task with no reply puts its line under the message that started it.
function taskLinesFor(list, tasks, saved) {
  const out = new Map();
  const all = (tasks || []).map((t) => ({ t, i: list.findIndex((m) => String(m.id) === String(t.ref)) })).filter((x) => x.i >= 0);
  const last = new Map(); // task -> index of its last reply
  list.forEach((m, k) => {
    if (STARTS.has(m.role)) return;
    const fin = (x) => x.t.finishedAt ?? Infinity;
    // Inside the run's own span first; a few milliseconds of slack either side otherwise.
    const own = all.find((x) => k > x.i && m.at >= x.t.startedAt && m.at <= fin(x)) || all.find((x) => k > x.i && m.at >= x.t.startedAt - 20 && m.at <= fin(x) + 30);
    if (own) last.set(own.t, k);
  });
  for (const { t, i } of all) {
    if (t.status === "running" || t.nothing || t.source === "room" || t.source === "huddle" || t.source === "group") continue;
    const j = last.get(t) ?? i;
    const took = duration(t.ms), cost = costWord(t);
    const text = t.status === "failed"
      ? (took && !/^under/.test(took) ? `after ${took}` : "") // the red bubble already says what went wrong; the chip and bubble are the failure, this is only how long it ran
      : t.status === "stopped" ? `Stopped${took ? ` after ${took}` : ""}` // calm: the owner or the budget ended it
      : `Done${took ? ` in ${took}` : ""}${cost ? ` · ${cost}` : ""}`;
    const chips = (saved || []).filter((x) => String(x.msg) === String(t.ref)).map(rememberChip).join("");
    // The green card is for a job: a routine or another Bot's ask, or a run that made something for the Library or a board. Plain replies get none.
    const made = MB.madeSomething(list[i]?.botId, list.slice(i, j + 1).map((m) => m.id));
    const isJob = t.source === "routine" || t.source === "bot" || made;
    // A run of a few seconds that made nothing ends on one quiet line (the check and grey words), not on the full green card.
    const quiet = !made && typeof t.ms === "number" && t.ms < 5000;
    const line = t.status === "done" || (t.status !== "failed" && t.status !== "stopped") ? (isJob ? finishCard(t, text, j >= 0 ? list[j] : null, quiet) : "") : !text ? "" : `<div class="timestamp task-line ${t.status === "failed" ? "failed" : ""}" title="${esc(text)}">${esc(text)}</div>`;
    out.set(j, (out.get(j) || "") + chips + line);
  }
  return out;
}

// "I'll remember: <line>" under the answer, with Undo (the server takes the line back).
const rememberChip = (x) => `<div class="remember-chip" data-scope="${esc(x.scope)}" data-raw="${esc(x.raw)}"><span class="rc-text"><b>I'll remember:</b> ${MB.u(x.text)}</span><button type="button" class="rc-undo" data-undo-memory>Undo</button></div>`;
// The one card a finished task ends on: the result, "Done in 2 min · $0.42", and a one-time burst (Calm and reduced motion: still).
const burstAt = new Map(); // task ref -> when its burst began
const FC_CHECK = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg>`;
function finishBurst(key, fresh) {
  if (reduced() || !fresh) return "";
  if (!burstAt.has(key)) burstAt.set(key, Date.now());
  const age = Date.now() - burstAt.get(key);
  if (age > 950) return "";
  return `<span class="fc-burst" aria-hidden="true">${Array.from({ length: 10 }, (_, k) => `<i style="--a:${k * 36}deg;animation-delay:${-age}ms"></i>`).join("")}</span>`;
}
function resultLine(m) {
  const t = String((m && m.text) || "").replace(/[#*_`>\[\]]/g, "").replace(/\s+/g, " ").trim();
  return t.length > 140 ? `${t.slice(0, 137)}…` : t;
}
function finishCard(t, text, reply, quiet) {
  const fresh = t.finishedAt != null && Date.now() - t.finishedAt < 20000;
  const res = ""; // the Bot's answer is the message right above, and the meta line already starts with "Done": say it once
  return `<div class="finish-card${quiet ? " quiet" : ""}" role="status" title="${esc(text)}"><span class="fc-badge">${FC_CHECK}${finishBurst("t" + t.ref, fresh)}</span><span class="fc-body">${res ? `<span class="fc-result">${MB.u(res)}</span>` : ""}<span class="fc-meta">${text.split(" · ").map((x) => `<span>${esc(x)}</span>`).join(" · ")}</span></span></div>`;
}
// A finished Sprint: ONE card with its name, summary, time and cost, and below it the Keep / Let go block from the Sprint page.
// The card is found from the lead's "The sprint X is done." message: the Sprint is looked up by name, then read whole (with its Sprint Bots).
async function loadSprintCards(botId) {
  const done = (messages[botId] || []).filter((m) => m.role === "bot" && /^The (project|sprint) .+ is done\./i.test(m.text || "")).slice(-3);
  if (!done.length) return [];
  const rooms = await api("GET", "/api/rooms");
  const out = [];
  for (const m of done) {
    const name = (m.text.match(/^The (?:project|sprint) (.+?) is done\./i) || [])[1];
    const hit = (Array.isArray(rooms) ? rooms : []).filter((r) => r.name === name && r.status === "done").sort((x, y) => Math.abs(x.updatedAt - m.at) - Math.abs(y.updatedAt - m.at))[0];
    if (!hit) continue;
    try { out.push({ messageId: m.id, sprint: await api("GET", `/api/rooms/${encodeURIComponent(hit.id)}`) }); } catch { /* skip this one */ }
  }
  return out;
}
function sprintCard(c) {
  const sp = c.sprint, took = duration(Math.max(0, (sp.updatedAt || 0) - (sp.createdAt || 0))), cost = sp.spent > 0 ? money(sp.spent) : "";
  const meta = `Done${took ? ` in ${took}` : ""}${cost ? ` · ${cost}` : ""}`;
  const summary = sp.result && sp.result.summary;
  return `<div class="finish-card sprint" data-room="${esc(sp.id)}" role="status"><span class="fc-badge">${FC_CHECK}${finishBurst("s" + c.messageId, sprintFresh.has(c.messageId))}</span>
    <span class="fc-body"><span class="fc-result">${MB.t("Sprint done: {0}", MB.u(sp.name))}</span>${summary ? `<span class="fc-result sub">${MB.u(summary)}</span>` : ""}<span class="fc-meta">${esc(meta)}</span>
    <span class="sc-bots" data-sc-bots="${esc(sp.id)}">${MB.sprintBots ? MB.sprintBots.render(sp) : ""}</span></span></div>`;
}
const sprintFresh = new Set(); // finish messages that arrived while this page was open

// Bot replies saved quietly during a room run fold under the room's note line (hidden until the line is opened).
const heldOpen = new Set(); // room message ids whose folded replies are showing
const isHeldBot = (m) => m.held && !STARTS.has(m.role);

function renderMessage(m, prev, before = prev) {
  // The time line is decided by the message just before this one in the chat, even when that one is folded away, so notes that arrive together share one time.
  let out = !before || m.at - before.at > 30 * 60000 ? `<div class="timestamp">${when(m.at)}</div>` : "";
  return out + renderMessageBody(m, prev) + MB._extras(m);
}
// Bot messages carry a still face in the state the message was written in: a question that waits is "needs", an error
// "fail", the rest "idle". Only the first of a run of Bot messages shows it; the others keep its column.
const isBotRow = (m) => !!m && !STARTS.has(m.role) && m.role !== "user" && !m.held;
function msgFace(m, prev) {
  if (!m.error && isBotRow(prev) && !(prev.question && !m.text)) return ""; // an error always shows its face
  const b = bot(m.botId) || bot(activeId);
  if (!b) return "";
  const st = isFailure(m) ? "fail" : m.question && m.question.picked == null && !m.question.expired ? "needs" : "idle";
  if (st === "idle" && !m.error) return ""; // the header already says who; only a question or an error (even a calm "Stopped.") shows the face
  return `<span class="mface">${faceHtml(b, 32, st, { still: true, dot: false })}</span>`;
}

// Steps in a chat: the lines that show a Bot's individual steps for a task (an approval that was answered, the answer,
// and the Bot's tool lines such as "Bash: allow (...)") fold into one quiet chip, "2 steps · $0.30", shut by default.
// A card that still needs an answer is never folded. The chip opens in place; raw command text shows only then.
const TOOL_LINE = /^(?:[A-Z][A-Za-z]*|mcp__[\w-]+): (?:allow|deny|allowed|denied)\b/;
const stepsOpen = new Set(); // ids of the first message of each opened chip
const isStepCard = (m) => !!(m.question && m.question.approval && m.question.picked != null && !m.question.expired && !m.text);
const isToolLine = (m) => m.role === "bot" && !m.question && !m.held && TOOL_LINE.test(String(m.text || "").trim());
const isAnswerEcho = (m, prev) => m.role === "user" && !!prev && prev.question && prev.question.picked != null && (prev.question.options || []).includes(m.text);
// Runs of foldable messages: Map(first index -> { idx: [indices], n: steps, task })
function stepRuns(list, tasks) {
  const runs = new Map(), skip = new Set();
  for (let i = 0; i < list.length; i++) {
    if (skip.has(i) || !(isStepCard(list[i]) || isToolLine(list[i]))) continue;
    const idx = [i];
    let n = 1;
    for (let j = i + 1; j < list.length; j++) {
      const m = list[j];
      if (isStepCard(m) || isToolLine(m)) { n++; idx.push(j); }
      else if (isAnswerEcho(m, list[j - 1]) || (idx.includes(j - 1) && isAnswerEcho(m, list[idx[idx.length - 1]]))) idx.push(j);
      else break;
    }
    idx.forEach((k) => skip.add(k));
    // The cost of the task these steps belong to: the latest finished task that started before them.
    const first = list[i];
    const task = (tasks || []).filter((t) => t.status !== "running" && !t.nothing && +t.ref < +first.id).sort((a, b) => +b.ref - +a.ref)[0] || null;
    runs.set(i, { idx, n, task });
  }
  return runs;
}
// Cross-Bot lines and tool use, as one calm line each (no paths, no commands in the first layer).
// "Anchor asked Scout": found from the other Bot's "peer" message (it carries who asked). Tapping it opens that Bot's chat.
const toolSteps = {}; // botId -> [{ ref, label, at }] from /api/tool-steps, oldest first
const toolOpen = new Set(); // "botId:ref" of the groups whose details are open
const TOOL_LABEL = /^(Running|Reading|Editing|Searching|Browsing|Using)\b/;

const T = {
  en: {
    lookedOne: "Looked at {n} file",
    lookedMany: "Looked at {n} files",
    changedOne: "Changed {n} file",
    changedMany: "Changed {n} files",
    ranOne: "Ran {n} step",
    ranMany: "Ran {n} steps",
    searchedOnce: "Searched",
    searchedMany: "Searched {n} times",
    browsed: "Browsed the web",
    used: "Used {name}",
    aTool: "a tool",
    andMore: " and more",
    asked: "{who} asked {other}",
    fromBot: "From {who}",
    replyFrom: "Reply from {who}",
    costPlan: "Uses your AI plan",
    costKey: "Paid per use with your key",
    costOwn: "Uses its own settings",
  },
  es: {
    lookedOne: "Miró {n} archivo",
    lookedMany: "Miró {n} archivos",
    changedOne: "Cambió {n} archivo",
    changedMany: "Cambió {n} archivos",
    ranOne: "Ejecutó {n} paso",
    ranMany: "Ejecutó {n} pasos",
    searchedOnce: "Buscó",
    searchedMany: "Buscó {n} veces",
    browsed: "Navegó por la web",
    used: "Usó {name}",
    aTool: "una herramienta",
    andMore: " y más",
    asked: "{who} le preguntó a {other}",
    fromBot: "De {who}",
    replyFrom: "Respuesta de {who}",
    costPlan: "Usa tu plan de IA",
    costKey: "Se paga por uso con tu clave",
    costOwn: "Usa sus propios ajustes",
  },
};

// ---- Words. t(key, vars) picks Spanish when the page language starts with "es" (same as features/accounts.js). Callers escape any vars they pass in. ----
const lang = () => {
  let l = "";
  try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
  return String(l).toLowerCase().startsWith("es") ? "es" : "en";
};
const t = (key, vars) => {
  const s = (T[lang()][key] ?? T.en[key] ?? key);
  return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
};
const toolPhrase = (verb, n, name) => verb === "Reading" ? t(n === 1 ? "lookedOne" : "lookedMany", { n })
  : verb === "Editing" ? t(n === 1 ? "changedOne" : "changedMany", { n })
  : verb === "Running" ? t(n === 1 ? "ranOne" : "ranMany", { n })
  : verb === "Searching" ? (n === 1 ? t("searchedOnce") : t("searchedMany", { n }))
  : verb === "Browsing" ? t("browsed") : t("used", { name });
// One plain sentence for a run's tool lines: "Looked at 3 files, searched, ran 2 steps".
function toolSentence(labels) {
  const order = [], count = {};
  for (const l of labels) {
    const verb = TOOL_LABEL.exec(l)?.[1];
    if (!verb) continue;
    const name = verb === "Using" ? (/^Using ([^:]+)/.exec(l)?.[1] || t("aTool")).trim() : "";
    const k = verb + "|" + name;
    if (!count[k]) { count[k] = 0; order.push([verb, name, k]); }
    count[k]++;
  }
  const parts = order.map(([v, n, k]) => toolPhrase(v, count[k], n));
  const shown = parts.slice(0, 3).map((p, i) => (i ? p[0].toLowerCase() + p.slice(1) : p));
  return shown.join(", ") + (parts.length > 3 ? t("andMore") : "");
}
// The chat shows tool lines per run (`ref` is the message that started it). The newest group of a Bot that is still working has no fold yet.
function toolGroups(botId) {
  const by = new Map();
  for (const r of toolSteps[botId] || []) { if (!TOOL_LABEL.test(r.label)) continue; if (!by.has(r.ref)) by.set(r.ref, []); by.get(r.ref).push(r.label); }
  return by;
}
function toolLine(botId, ref, labels, live) {
  const say = toolSentence(labels);
  if (!say) return "";
  if (live) return `<div class="timestamp tool-line live" role="status"><span class="tl-say">${esc(say)}</span></div>`;
  const key = `${botId}:${ref}`, open = toolOpen.has(key);
  return `<div class="timestamp tool-line ${open ? "open" : ""}">
    <button type="button" class="tl-fold" data-tools="${esc(key)}" aria-expanded="${open}">${IC.chev}<span class="tl-say">${esc(say)}</span></button>
    <ul class="tl-body" ${open ? "" : "hidden"}>${labels.map((l) => `<li>${esc(l)}</li>`).join("")}</ul></div>`;
}
const smallFace = (id) => { const o = bot(id); return o ? `<span class="xb-face">${faceHtml(o, 20, "idle", { still: true, dot: false })}</span>` : ""; };
// Lines "<this Bot> asked <other Bot>" for this chat: the other Bots' "peer" messages that this Bot sent.
function askedLines(b, list) {
  const out = [];
  for (const o of bots) {
    if (o.id === b.id) continue;
    const ml = messages[o.id];
    if (!Array.isArray(ml)) continue;
    for (const m of ml) {
      if (m.role !== "peer" || m.fromBot !== b.id || m.held) continue;
      let i = -1;
      for (let k = 0; k < list.length; k++) if ((list[k].at || 0) <= (m.at || 0)) i = k;
      if (i < 0) continue;
      out.push([i, `<div class="timestamp xbot-line"><button type="button" class="xb-link" data-open-bot="${esc(o.id)}">${smallFace(o.id)}<span class="xb-t">${esc(t("asked", { who: b.name, other: o.name }))}</span></button></div>`]);
    }
  }
  return out;
}
async function loadToolSteps(id) {
  try {
    const r = await api("GET", `/api/tool-steps?bot=${encodeURIComponent(id)}`);
    const next = Array.isArray(r.items) ? r.items : [];
    if (JSON.stringify(next) !== JSON.stringify(toolSteps[id] || null)) { toolSteps[id] = next; if (activeId === id && !MB.state.view) renderChat(true); }
  } catch { toolSteps[id] ||= []; }
}
const toolTimers = {};
const toolSoon = (id) => { clearTimeout(toolTimers[id]); toolTimers[id] = setTimeout(() => loadToolSteps(id), 350); };

const unfolded = new Set(); // answered cards the user opened again

// One shape for every card that needs you. Answered cards fold to a one-line receipt.
const askLabel = (q) => (q.loginForm ? "Private form" : q.approval ? "Needs your approval" : q.handoff ? "Needs your action" : "Your decision") + (MB.askedBy?.(q) || ""); // askedBy: set by features/seats.js ("asked by Ana")
function receiptOf(q) {
  // A typed answer picks past the last option (q.picked === options.length) and the text sits in q.answer.
  const typed = q.picked != null && q.picked >= (q.options || []).length;
  const opt = typed ? String(q.answer ?? "") : q.options?.[q.picked] ?? "";
  // html: our words are written plain (translated), what the Bot offered or you wrote is marked as yours.
  if (q.expired) return { label: "Expired", html: "Expired", denied: true };
  if (q.approval) {
    const denied = !typed && (q.picked === 1 || /^(deny|no|reject|cancel)\b/i.test(opt));
    const own = denied || q.picked === 0;
    return { label: denied ? "Denied" : q.picked === 0 ? "Approved" : opt, html: denied ? "Denied" : q.picked === 0 ? "Approved" : own ? "" : MB.u(opt), denied };
  }
  return { label: typed ? (opt ? `You wrote: ${opt}` : "Answered") : opt || "Answered", html: typed ? (opt ? MB.t("You wrote: {0}", MB.u(opt)) : "Answered") : opt ? MB.u(opt) : "Answered", denied: false };
}

// Titles the server writes itself (a monthly cap, a usage limit, a review, a login to save) read in the user's language; any other title is the Bot's and stays as written.
function serverTitle(title, approval) {
  const s = String(title || "");
  let m;
  // An approval's title is the sentence of ours that says what is asked ("Deploy to the live site"): read in the user's language, in Waiting and Today too.
  if (approval && window.MBI18N && MBI18N.lang === "es") return MB.u(MBI18N.tr(s));
  if ((m = /^(.+) reached its monthly cap$/.exec(s))) return MB.t("{0} reached its monthly cap", MB.u(m[1]));
  if (s === "Claude usage limit reached") return MB.t(s);
  if ((m = /^Review: (.+)$/.exec(s))) return MB.t("Review: {0}", MB.u(m[1]));
  if ((m = /^Save a login for (.+)$/.exec(s))) return MB.t("Save a login for {0}", MB.u(m[1]));
  return serverText(s) ?? MB.u(s);
}
// Text the server writes with a fixed shape (alerts, cap and usage-limit cards, approvals the app itself asks for), read in the user's language.
// [what the server writes, the dictionary key]; each part in the text fills {0}, {1}... and stays as written (a name, an amount, a time).
// Only these shapes: a Bot's or a person's words never match, and in English nothing here runs (null: the caller keeps its own path).
const SERVER_TEXT = [
  [/^(Claude|Codex) usage limit reached$/, "{0} usage limit reached"],
  [/^Spending is at (\d+)% of your monthly limit$/, "Spending is at {0}% of your monthly limit"],
  [/^(\$[\d.,]+) of (\$[\d.,]+) this month\. Change the limit in Settings, Usage\.$/, "{0} of {1} this month. Change the limit in Settings, Usage."],
  [/^Disk space is low$/, "Disk space is low"],
  [/^Disk space is low: (\d+)% free \((.+)\)\. Clean up temp files in Settings, Computer\.$/, "Disk space is low: {0}% free ({1}). Clean up temp files in Settings, Computer."],
  [/^The sprint "(.+)" reached its (\$[\d.,]+) budget$/, 'The sprint "{0}" reached its {1} budget'],
  [/^The sprint "(.+)" reached its limit of (\d+) notes$/, 'The sprint "{0}" reached its limit of {1} notes'],
  [/^Raise the budget on the sprint page to let it continue, or close the sprint\.$/, "Raise the budget on the sprint page to let it continue, or close the sprint."],
  [/^Raise the note limit on the sprint page to let it continue, or close the sprint\.$/, "Raise the note limit on the sprint page to let it continue, or close the sprint."],
  [/^The group chat "(.+)" reached its (\$[\d.,]+) daily cap$/, 'The group chat "{0}" reached its {1} daily cap'],
  [/^Raise the daily cap on the group chat, or resume it tomorrow\.$/, "Raise the daily cap on the group chat, or resume it tomorrow."],
  [/^Bot cap: (\$[\d.,]+) of (\$[\d.,]+) this month, at API prices\. Its work waits; nothing failed\. Raise the cap to (\$[\d.,]+) to carry on now, or keep it paused until next month\.$/, "Bot cap: {0} of {1} this month, at API prices. Its work waits; nothing failed. Raise the cap to {2} to carry on now, or keep it paused until next month."],
  [/^Raise the cap to (\$[\d.,]+)$/, "Raise the cap to {0}"],
  [/^Keep it paused$/, "Keep it paused"],
  [/^The API limit was reached$/, "The API limit was reached"],
  [/^Paused: the API limit of (\$[\d.,]+) this month was reached\. Raise it to carry on\.$/, "Paused: the API limit of {0} this month was reached. Raise it to carry on."],
  [/^Paused: the API limit of (\$[\d.,]+) in total was reached\. Raise it to carry on\.$/, "Paused: the API limit of {0} in total was reached. Raise it to carry on."],
  [/^Raise to (\$[\d.,]+)$/, "Raise to {0}"],
  [/^Pay-per-use spending is (\$[\d.,]+) of the (\$[\d.,]+) limit this month\. Work that uses paid AI waits\. Plans and subscriptions are never counted\. Raise the limit to carry on\.$/, "Pay-per-use spending is {0} of the {1} limit this month. Work that uses paid AI waits. Plans and subscriptions are never counted. Raise the limit to carry on."],
  [/^Pay-per-use spending is (\$[\d.,]+) of the (\$[\d.,]+) limit in total\. Work that uses paid AI waits\. Plans and subscriptions are never counted\. Raise the limit to carry on\.$/, "Pay-per-use spending is {0} of the {1} limit in total. Work that uses paid AI waits. Plans and subscriptions are never counted. Raise the limit to carry on."],
  [/^Hold them$/, "Hold them"],
  [/^1 job start again at (.+), one at a time\. Hold them to start them yourself\.$/, "1 job start again at {0}, one at a time. Hold them to start them yourself."],
  [/^(\d+) jobs start again at (.+), one at a time\. Hold them to start them yourself\.$/, "{0} jobs start again at {1}, one at a time. Hold them to start them yourself."],
  [/^1 job wait for you to press Resume\.$/, "1 job wait for you to press Resume."],
  [/^(\d+) jobs wait for you to press Resume\.$/, "{0} jobs wait for you to press Resume."],
  [/^Build this team\?$/, "Build this team?"],
  [/^Start a project: (.+)$/, "Start a project: {0}"],
  [/^(.+) wants to change (.+)'s soul$/, "{0} wants to change {1}'s soul"],
];
function serverText(text) {
  if (!window.MBI18N || MBI18N.lang !== "es") return null;
  const s = String(text ?? "");
  for (const [re, key] of SERVER_TEXT) {
    const m = re.exec(s);
    if (m) return MB.t(key, ...m.slice(1).map((x) => MB.u(x)));
  }
  return null;
}
function askCard(m) {
  const q = m.question, done = q.picked != null, open = done && unfolded.has(m.id), rc = done ? receiptOf(q) : null;
  const left = q.approval && q.expiresAt && !done ? `<span class="approval-expires" data-expires="${q.expiresAt}">${expiresIn(q.expiresAt)}</span>` : "";
  const opts = (q.options || []).map((o, k) => {
    // Approvals: two buttons, then any further choices as quiet links on one line under them.
    if (q.approval && k >= 2) return `<button type="button" class="option link ${q.picked === k ? "picked" : ""}" data-k="${k}">${esc(o)}</button>`;
    if (q.approval) return `<button class="option mb-btn ${k === 0 ? "signal" : ""} ${q.picked === k ? "picked" : ""}" data-k="${k}"><span class="key">${"ABCDEF"[k]}</span>${esc(o)}</button>`;
    return `<button class="option ${q.picked === k ? "picked" : ""}" data-k="${k}"><span class="key">${"ABCDEF"[k]}</span><span class="o-text">${serverText(o) ?? esc(o)}</span></button>`;
  });
  return `<div class="bubble question ask ${q.approval ? "approval" : ""} ${done ? "done answered" : ""} ${open ? "open" : ""} ${rc?.denied ? "denied" : ""}" data-id="${m.id}">
    ${done ? `<button type="button" class="receipt" data-fold="${m.id}" aria-expanded="${open}" title="Show the card again">${rc.denied ? IC.x : IC.check}<span class="r-text ell"><b>${rc.html}</b> · ${serverTitle(q.title, q.approval)}</span><span class="mono">${clockTime(m.at)}</span>${IC.chev}</button>` : ""}
    <div class="ask-head"><span class="lbl"><i class="live-dot" style="--c:var(--signal)"></i>${askLabel(q)}</span><span class="spacer"></span>${done ? "" : MB.cards?.chip(m.id) || ""}${left}</div>
    <div class="ask-fold"><div><div class="ask-body">
      <h4>${q.approval || MB.lang !== "es" ? esc(q.title) : serverTitle(q.title)}</h4>
      ${q.limitRaise && q.detail ? `<p class="mb-sub">${serverText(q.detail) ?? esc(q.detail)}</p>` : ""}
      ${q.kind === "setting" && q.detail ? `<p class="mb-sub">${MB.u(q.detail.replace(/^Why: /, ""))}</p>` : ""}
      ${q.approval && !(q.kind === "setting") && (q.detail || q.rule) ? `<details class="more ask-fold2"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>Show details</span></summary><div class="more-b">${q.detail ? `<pre class="approval-detail">${esc(q.detail)}</pre>` : ""}${q.rule ? `<div class="approval-rule">${IC.info}<span>${esc(MB.ruleLabel(q.rule))}</span></div>` : ""}</div></details>` : ""}
      ${q.expired ? `<div class="approval-expired">No answer in time, so it was not done.</div>` : ""}
      ${q.handoff && !done ? `<button class="open-screen mb-btn signal">${IC.hand}Take control</button>` : ""}
      ${q.approval ? `<div class="btns">${opts.slice(0, 2).join("")}</div>${opts.length > 2 ? `<div class="btns-more">${opts.slice(2).join("")}</div>` : ""}` : `<div class="opts">${opts.join("")}</div>`}
    </div></div></div></div>`;
}

// Opening "Show details" on an approval must never push Approve and Deny off the screen: bring them into view.
document.addEventListener("toggle", (e) => {
  if (!e.target.matches?.("details.ask-fold2") || !e.target.open) return;
  const btns = e.target.closest(".ask")?.querySelector(".btns");
  if (btns) requestAnimationFrame(() => btns.scrollIntoView({ block: "nearest", behavior: "smooth" }));
}, true);

function loginCard(m) {
  const q = m.question, f = q.loginForm, done = q.picked != null;
  return `<div class="bubble question ask login-form ${done ? "answered" : ""}" data-id="${m.id}">
    <div class="ask-head"><span class="lbl"><i class="live-dot" style="--c:var(--signal)"></i>${askLabel(q)}</span></div>
    <div class="ask-body">
      <h4>${serverTitle(q.title)}</h4>
      ${done ? `<div class="approval-expired">${q.picked === 0 ? "Saved in the vault. The Bot can sign in but never sees the password." : "Cancelled."}</div>` : `
      <div class="login-site">${esc(f.url)}</div>
      <input class="lf-user" autocomplete="off" placeholder="User name or email">
      <input class="lf-pass" type="password" autocomplete="new-password" placeholder="Password">
      <div class="lf-note">Goes straight into the encrypted vault. Not saved in the chat, and the Bot never sees it.</div>
      <div class="lf-error"></div>
      <div class="lf-buttons"><button class="lf-cancel mb-btn ghost">Cancel</button><button class="lf-save mb-btn primary">Save login</button></div>`}
    </div></div>`;
}

// A routine's message reads "Name: instruction". The line in the chat shows the name only; the instruction stays out of the way.
const routineLabel = (t) => { const i = String(t).indexOf(": "); return (i > 0 && i <= 80 && !/[\u201c\u201d]/.test(String(t).slice(0, i)) ? String(t).slice(0, i) : String(t)).trim(); };
// A short one-line confirmation ("Added to ...", "Saved ...") is a quiet line, not a bubble with a row of buttons.
const isQuietNote = (m, prev) => prev && prev.role === "bot" && !prev.question && !m.error && !m.question && !m.stopped && typeof m.text === "string" && m.text.length <= 90 && !/\n/.test(m.text.trim())
  && /^(Added to|Saved( to)?|Updated|Renamed|Created|Moved to)/.test(m.text.trim());
function renderMessageBody(m, prev) {
  let out = "";
  const face = msgFace(m, prev), cardFace = m.text ? "" : face;
  const custom = m.question && MB._cards.find((c) => c.match(m));
  if (custom) return (m.text ? `<div class="msg-row bot" data-id="${m.id}">${face}<div class="bubble ${m.error ? "error" : ""} ${stoppedByOwner(m) ? "calm" : ""}">${mdBot(m.text)}</div>${actionsFor(m)}</div>` : "")
    + `<div class="msg-row bot">${cardFace}<div class="bubble question mb-card" data-id="${m.id}" data-card="${custom.id}">${custom.render(m)}</div></div>`;
  if (m.role === "routine" && /^Call( · \d+ min)?$/.test(m.text)) return out + `<div class="timestamp routine call-line">${esc(m.text)}</div>`;
  if (m.role === "routine") return out + `<div class="timestamp routine">Routine · ${esc(routineLabel(m.text))}</div>`;
  // A card's answer that reached the Bot after it stopped waiting: a quiet line, never a bubble you seem to have typed.
  if (m.role === "card") return out + `<div class="timestamp routine card-answer">Your answer reached ${esc(bot(m.botId)?.name || "the Bot")}</div>`;
  // A note from a room, delivered to this Bot. One quiet line: neither you nor the Bot wrote it.
  if (m.role === "room") {
    const name = /^\(Room "([\s\S]*?)"\. Goal:/.exec(m.text || "")?.[1] || "";
    const room = name && MB.rooms?.byName?.(name);
    const label = name ? (room ? `<button type="button" class="rm-link" data-room-open="${esc(room.id)}">${MB.u(name)}</button>` : MB.u(name)) : "";
    const held = m._held || [];
    if (!held.length) return `<div class="timestamp room-note">Sprint note${label ? ` · ${label}` : ""}</div>`;
    const open = heldOpen.has(m.id);
    return `<div class="timestamp room-note has-held"><button type="button" class="rn-toggle" data-held="${m.id}" aria-expanded="${open}" title="${MB.t(open ? "Hide the reply" : "Show the reply")}">Sprint note${IC.chev}</button>${label ? ` · ${label}` : ""}</div>
      <div class="rn-held" data-held-body="${m.id}" ${open ? "" : "hidden"}>${held.map((h) => renderMessageBody(h) + MB._extras(h)).join("")}</div>`;
  }
  // A Huddle question, delivered to this Bot: one quiet line, its held replies folded after it like a room note.
  if (m.role === "huddle") {
    const name = /^\(Huddle "([\s\S]*?)"\. Text you write/.exec(m.text || "")?.[1] || "";
    const label = name ? MB.u(name) : "";
    const held = m._held || [];
    if (!held.length) return `<div class="timestamp room-note">Huddle question${label ? ` · ${label}` : ""}</div>`;
    const open = heldOpen.has(m.id);
    return `<div class="timestamp room-note has-held"><button type="button" class="rn-toggle" data-held="${m.id}" aria-expanded="${open}" title="${MB.t(open ? "Hide the reply" : "Show the reply")}">Huddle question${IC.chev}</button>${label ? ` · ${label}` : ""}</div>
      <div class="rn-held" data-held-body="${m.id}" ${open ? "" : "hidden"}>${held.map((h) => renderMessageBody(h) + MB._extras(h)).join("")}</div>`;
  }
  // A Group chat run, delivered to this Bot: the same quiet line as a Huddle question.
  if (m.role === "group") {
    const name = /^\(Group chat "([\s\S]*?)"\. /.exec(m.text || "")?.[1] || "";
    const label = name ? MB.u(name) : "";
    const held = m._held || [];
    if (!held.length) return `<div class="timestamp room-note">Group chat message${label ? ` · ${label}` : ""}</div>`;
    const open = heldOpen.has(m.id);
    return `<div class="timestamp room-note has-held"><button type="button" class="rn-toggle" data-held="${m.id}" aria-expanded="${open}" title="${MB.t(open ? "Hide the reply" : "Show the reply")}">Group chat message${IC.chev}</button>${label ? ` · ${label}` : ""}</div>
      <div class="rn-held" data-held-body="${m.id}" ${open ? "" : "hidden"}>${held.map((h) => renderMessageBody(h) + MB._extras(h)).join("")}</div>`;
  }
  if (m.role === "peer" || m.role === "reply") {
    const who = bot(m.fromBot)?.name || "another Bot";
    const label = t(m.role === "peer" ? "fromBot" : "replyFrom", { who: esc(who) });
    const tag = bot(m.fromBot) ? `<button type="button" class="xb-link in-from" data-open-bot="${esc(m.fromBot)}">${smallFace(m.fromBot)}<span class="xb-t">${label}</span></button>` : label;
    const all = m.role === "peer" && m.detail && m.detail !== m.text ? `<details class="more err-detail"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>Show all</span></summary><div class="more-b peer-brief">${md(plainSrc(m.detail, true))}</div></details>` : "";
    return out + `<div class="msg-row peer"><div class="bubble"><div class="from">${tag}</div>${mdBot(m.text)}${all}</div></div>`;
  }
  // The owner's answer on a Board or a Doc passage: a quiet card with a plain headline, never the Bot's instructions.
  if (m.role === "user" && (m.kind === "review" || m.kind === "change")) {
    const [head, ...rest] = String(m.text || "").split("\n");
    return out + `<div class="msg-row user" data-id="${m.id}"><div class="review-note"><div class="rn-head">${esc(head)}</div>${rest.map((l) => `<div class="rn-line">${esc(l)}</div>`).join("")}</div>${meFace(32)}</div>`;
  }
  if (m.role === "user") { const sp = MB.quote ? MB.quote.split(m.text) : { quotes: [], rest: m.text }; return out + `<div class="msg-row user" data-id="${m.id}">${MB.reactions ? MB.reactions.addButton() : ""}${MB.revisions ? MB.revisions.editButton(m) : ""}<div class="bubble">${sp.quotes.length ? MB.quote.sentHtml(sp.quotes) : ""}${esc(sp.rest).replace(/\n/g, "<br>")}</div>${meFace(32)}</div>`; }
  if (m.text && isQuietNote(m, prev) && !(m.reactions || []).length) { out += `<div class="timestamp routine quiet-note" data-id="${m.id}">${esc(m.text.trim())}</div>`; }
  else if (m.text) {
    out += `<div class="msg-row bot" data-id="${m.id}">${face}<div class="bubble ${m.error ? "error" : ""} ${stoppedByOwner(m) || m.kind === "passing" ? "calm" : ""}">${(m.error && serverText(m.text)) || mdBot(m.text)}${m.detail ? `<details class="more err-detail"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>${MB.t("Show details")}</span></summary><div class="more-b"><pre>${esc(m.detail)}</pre></div></details>` : ""}</div>${actionsFor(m)}</div>`;
  }
  if (m.question && m.question.loginForm) return out + `<div class="msg-row bot">${cardFace}${loginCard(m)}</div>`;
  if (m.question) out += `<div class="msg-row bot">${cardFace}${askCard(m)}</div>`;
  return out;
}

function expiresIn(at) {
  const min = Math.max(0, Math.ceil((at - Date.now()) / 60000));
  return min <= 1 ? "Expires in under a minute" : `Expires in ${min} min`;
}

const mmss = (sec) => `${Math.floor(sec / 60)}:${String(Math.floor(sec % 60)).padStart(2, "0")}`;
// Clocks that count up (the work trail, the drive timer) carry data-since, in milliseconds.
function tickClocks() {
  document.querySelectorAll("[data-since]").forEach((el) => (el.textContent = mmss(Math.max(0, (Date.now() - +el.dataset.since) / 1000))));
}
let tickCount = 0;
setInterval(() => {
  tickClocks();
  if (++tickCount % 30 === 0) document.querySelectorAll(".approval-expires").forEach((el) => (el.textContent = expiresIn(+el.dataset.expires)));
  // Faces (spec 0.16): stuck comes from time passing, not from an event, so look again once a minute while a Bot works.
  if (tickCount % 60 === 0 && bots.some((b) => b.working || b.job)) {
    const now = bots.map((b) => faceState(b)).join();
    if (now !== tickFaces) { tickFaces = now; render(); }
  }
}, 1000);
let tickFaces = "";

// A handoff the Bot is still waiting on (the card that asks for your hands).
const openHandoff = (id) => (messages[id] || []).findLast((m) => m.question?.handoff && m.question.picked == null);

// The work trail: the last three status lines the Bot reported in this run. Kept in the page only.
const trails = {}; // botId -> { start, lines }
function trailOf(b) {
  const t = (trails[b.id] ||= { start: Date.now(), lines: [] });
  const s = plainStatus(b.status);
  if (s && s !== "Working" && t.lines.at(-1) !== s) t.lines = [...t.lines, s].slice(-3);
  return t;
}
function trailHtml(b) {
  const t = trailOf(b);
  // The status words are ours (translated); a job title is the Bot's (kept).
  const sayHtml = t.lines.at(-1) ? esc(t.lines.at(-1)) : b.job?.title && calmTitle(b.job.title) ? jobTitleHtml(b.job) : "Working";
  return `<div class="msg-row bot work-row">${botFace(b, "working")}<div class="bubble working-bubble" style="--c:${esc(b.color)}" role="status">
    <div class="wline"><span class="think mo-loop" aria-hidden="true"><i></i><i></i><i></i></span><span class="wsay">${sayHtml}…</span></div>
    <div class="wfoot"><span class="mono" data-since="${t.start}">0:00</span><span class="spacer"></span>
      <button class="mb-btn ghost sm" id="watch" title="Watch ${esc(b.name)}'s computer">Watch</button><button class="mb-btn ghost sm" id="stop">Stop</button></div></div></div>`;
}

// What this Bot cost today, from its finished tasks (loaded when its chat opens). "" when nothing yet.
function costTodayNum(id) {
  const nowMs = Date.now(), zp = zoneParts(nowMs), d0 = nowMs - (((zp.hour * 60 + zp.minute) * 60 + zp.second) * 1000 + (nowMs % 1000));
  return (taskLists[id] || []).filter((t) => t.status !== "running" && !t.nothing && (t.finishedAt || t.startedAt) >= d0).reduce((n, t) => n + (t.costUsd || 0), 0);
}
function costToday(id) {
  const nowMs = Date.now(), zp = zoneParts(nowMs), d0 = nowMs - (((zp.hour * 60 + zp.minute) * 60 + zp.second) * 1000 + (nowMs % 1000)); // the start of the owner's day
  const sum = (taskLists[id] || []).filter((t) => t.status !== "running" && !t.nothing && (t.finishedAt || t.startedAt) >= d0).reduce((n, t) => n + (t.costUsd || 0), 0);
  return sum > 0 ? `${money(sum)} today` : "";
}
// Top of the chat: a live face, the name, one line in the state's colour with today's cost, the poster behind the right
// side, and the Watch button.
function renderPill() {
  const b = bot(activeId);
  if (!b) return;
  const st = wallState(b);
  const line = statusLine(b, st), cost = costToday(b.id);
  // One status sentence, as the mockup writes it: "Working: drafting the email", "Needs you: approve a form".
  const sayJob = (kind, t) => (kind === "working" && b.job?.status === "working" && t === b.job.title ? `Working: ${t}` : kind === "needs" && b.job?.status === "needs_you" ? `Needs you: ${t}` : t);
  void sayJob; // the header shows one plain word only: the activity line (paths, commands, job titles) lives in the thread's "Show work" fold and in Settings > Activity
  const lineText = { working: "Working…", needs: "Needs you", failed: "Failed", stopped: "Failed", paused: "Waiting", done: "Done", mine: "You're driving" }[line[0]] || "";
  const head = document.querySelector(".chat-header");
  head.style.cssText = pokeVars(b);
  head.style.setProperty("--c", b.color);
  head.dataset.state = st;
  // "Needs you" never stands alone: the header names what for (the same line the Chats list uses), and it goes as soon as the item closes.
  const needsHtml = line[0] === "needs" ? (line[3] || esc(line[1] || lineText)) : "";
  const key = [b.id, b.name, b.color, b.shape, temperOf(b), faceState(b), b.primary, lineText, line[0], cost, isSprintBot(b), needsHtml].join("\u0001");
  const pill = $("bot-pill");
  if (pill._key !== key) {
    pill._key = key;
    const hadFocus = document.activeElement === pill;
    pill.innerHTML = `${faceHtml(b, 38, faceState(b), { still: false, big: true })}<div class="wb"><div class="n"><span class="ell">${esc(b.name)}</span>${b.primary ? STAR : ""}${isSprintBot(b) ? SPRINT_TAG : ""}</div>
      <div class="s ${line[0]}"><span class="st">${needsHtml || esc(lineText)}</span></div></div>`;
    if (hadFocus) pill.focus({ preventScroll: true });
  }
  pill.style.setProperty("--c", b.color);
  pill.title = MB.t("Edit Bot");
  pill.setAttribute("aria-label", `${MB.t("Edit Bot")}: ${b.name}`);
  // The faint Bot poster inside the header's clip (never in the fade).
  // The ring on the Watch button follows the same state as the Screen: Bot colour while it works,
  // amber while it waits for your hands, blue while you drive.
  const mode = screenMode(b);
  const w = $("screen-btn");
  w.style.setProperty("--c", b.color);
  w.classList.toggle("on", !$("screen").hidden && screenBotId === b.id);
  for (const k of ["working", "hands", "mine"]) w.classList.toggle(k, mode === k);
  w.title = `Watch ${b.name}'s screen`;
  w.setAttribute("aria-pressed", String(w.classList.contains("on")));
  const wl = mode === "hands" ? "NEEDS YOU" : b.working ? '<i class="live-dot"></i>LIVE' : "IDLE";
  const wh = `<span class="tile">${IC.monitor}</span><span class="lb">${mode === "mine" ? "You're driving" : "Watch"}${mode === "mine" ? "" : `<small>${wl}</small>`}</span>`;
  if (w._h !== wh) { w._h = wh; w.innerHTML = wh; }
}

const botFace = (b, st) => `<span class="mface">${faceHtml(b, 32, st, { still: true, dot: false })}</span>`;
const SUGGESTIONS = [["Set up a routine", "Set up a routine to "], ["Give it a job", "Your job: "]];

const CHAT_WINDOW = 200, chatStart = {}, chatHold = {}; // chatStart: botId -> index of the first message the open chat draws (200 is what the server loads, so a fresh chat is never cut). chatHold: the reader asked for earlier messages, so the start stays until the chat is opened again
function renderChat(keepScroll) {
  const b = bot(activeId);
  if (!b) { $("messages").innerHTML = ""; return; }
  // Words are selected for a reply: a redraw would clear them, so it waits until the selection is let go.
  if (MB.quote?.holding(`bot:${activeId}`)) { MB.quote.whenFree(() => renderChat(keepScroll), "chat"); return; }
  MB.quote?.refresh(`bot:${activeId}`);
  const el = $("messages");
  const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
  renderPill();
  $("input").placeholder = `Message ${b.name}`;
  $("composer").style.setProperty("--c", b.color);
  const list = messages[b.id] || [];
  for (const id of Object.keys(trails)) if (!bot(id)?.working) delete trails[id];
  // Held Bot replies right after a room note fold into that note's line instead of showing as bubbles.
  const folded = new Set();
  list.forEach((m, i) => {
    if (m.role !== "room" && m.role !== "huddle" && m.role !== "group") return;
    m._held = [];
    for (let k = i + 1; k < list.length && isHeldBot(list[k]); k++) { m._held.push(list[k]); folded.add(k); }
  });
  const lines = taskLinesFor(list, taskLists[b.id], savedLines[b.id]);
  for (const c of sprintCards[b.id] || []) {
    const i = list.findIndex((m) => m.id === c.messageId);
    if (i >= 0) lines.set(i, (lines.get(i) || "") + sprintCard(c));
  }
  for (const [i, h] of askedLines(b, list)) lines.set(i, (lines.get(i) || "") + h);
  const tg = toolGroups(b.id), lastRef = [...tg.keys()].at(-1);
  for (const [ref, labels] of tg) {
    const i = list.findIndex((m) => String(m.id) === ref);
    if (i >= 0) lines.set(i, (lines.get(i) || "") + toolLine(b.id, ref, labels, !!b.working && ref === lastRef));
  }
  const runs = stepRuns(list, taskLists[b.id]), inRun = new Set([...runs.values()].flatMap((r) => r.idx));
  // The message before this one as the page shows it: a steps chip or a folded note line in between breaks a run of Bot items, so the
  // first visible Bot item after it carries the face (an approval card after a folded chip, an error after anything).
  const pv = (i) => (i > 0 && !folded.has(i - 1) && !inRun.has(i - 1) ? list[i - 1] : null);
  // A long chat draws only its latest messages (the cost of a redraw grows with every row); a button above them brings back 100 more.
  // At the bottom the start follows the end; scrolled up it stays, so the text under the reader never jumps. A steps run is never cut in two.
  let start = chatStart[b.id] ?? Math.max(0, list.length - CHAT_WINDOW);
  if (!keepScroll) delete chatHold[b.id];
  if (!chatHold[b.id] && (atBottom || !keepScroll || chatStart[b.id] === undefined)) start = Math.max(start, list.length - CHAT_WINDOW);
  start = Math.max(0, Math.min(start, list.length));
  for (const r of runs.values()) if (r.idx[0] < start && start <= r.idx[r.idx.length - 1]) start = r.idx[0];
  chatStart[b.id] = start;
  let html = (start ? `<div class="earlier-row"><button type="button" class="mb-btn ghost sm" data-earlier="${b.id}">Show earlier messages (${start})</button></div>` : "") + list.map((m, i) => {
    if (i < start) return "";
    if (folded.has(i)) return "";
    const run = runs.get(i);
    if (run) {
      // The step log is detail: "Show work (1 step)", closed. It opens by itself when the run failed. (No money here.)
      const open = stepsOpen.has(m.id) || run.task?.status === "failed";
      const label = `Show work (${run.n} ${run.n === 1 ? "step" : "steps"})`;
      return `<div class="steps-fold ${open ? "open" : ""}"><button type="button" class="steps-chip" data-steps="${m.id}" aria-expanded="${open}"><span class="mb-chip">${IC.chev}${esc(label)}</span></button>${
        `<div class="steps-body" ${open ? "" : "hidden"}>${run.idx.map((k) => renderMessage(list[k], list[k - 1])).join("")}</div>`}</div>` + (lines.get(i) || "");
    }
    if (inRun.has(i)) return lines.get(i) || "";
    // The Stop press writes its own "Stopped." message; when "Stopped after 4 s" already stands under it, the bubble would only say it twice.
    if (stoppedByOwner(m) && String(m.text || "").trim() === "Stopped." && !m.question && /task-line[^>]*>Stopped/.test(lines.get(i) || "")) return lines.get(i);
    return renderMessage(m, pv(i), list[i - 1]) + (lines.get(i) || "");
  }).join("");
  for (const f of failedSends[b.id] || []) {
    html += `<div class="msg-row user failed" data-fail="${f.id}"><div class="bubble">${esc(MB.quote ? MB.quote.split(f.text).rest : f.text).replace(/\n/g, "<br>")}</div>${meFace(32)}</div>
      <div class="send-fail" role="alert"><button type="button" class="sf-retry" data-sf-retry="${f.id}" title="${esc(f.why || "")}">Not sent. Tap to retry.</button><button type="button" class="sf-drop" data-sf-drop="${f.id}">Remove</button></div>`;
  }
  if (!list.length && !b.working && !(failedSends[b.id] || []).length) {
    html = `<div class="mb-empty"><span class="bob">${faceHtml(b, 72, "idle", { still: false, big: true })}</span><div class="t">Message ${esc(b.name)} to get started</div>
      <div class="s">Ask a question, hand over a job, or set up something that repeats.</div>
      <div class="suggest">${SUGGESTIONS.map(([t, v]) => `<button class="mb-btn" data-prefill="${esc(v)}">${esc(t)}</button>`).join("")}</div></div>`;
  }
  if (b.working) {
    const draft = drafts[b.id];
    if (draft) html += `<div class="msg-row bot draft-row" data-draft="1">${botFace(b, "working")}<div class="bubble">${mdBot(draft, b?.name)}</div></div>`;
    html += trailHtml(b);
  } else if (fx[b.id] === "thinking") {
    // Sent, and nothing back yet: three blocks in the Bot's colour take turns.
    html += `<div class="msg-row bot thinking-row">${botFace(b, "thinking")}<div class="bubble working-bubble" style="--c:${esc(b.color)}"><div class="wline"><span class="think mo-loop" role="status" aria-label="${esc(b.name)} is thinking"><i></i><i></i><i></i></span><span class="wsay">Working…</span></div></div></div>`;
  }
  // Keep what the user is typing in a login form across re-renders.
  const typed = [...el.querySelectorAll(".login-form")].map((c) => [c.dataset.id, c.querySelector(".lf-user")?.value, c.querySelector(".lf-pass")?.value, c.contains(document.activeElement) ? document.activeElement.className : ""]);
  // Only the rows that changed are replaced. A redraw that changes nothing (a Bot's face or status event) leaves the chat as it is, so the
  // browser has no layout or paint to do; a new message replaces only the tail. Every node that is replaced is new, so only new nodes are wired.
  const tm0 = performance.now();
  const fresh = patchChat(el, html);
  const tm1 = performance.now();
  for (const slot of fresh.flatMap((n) => (n.matches?.("[data-sc-bots]") ? [n] : []).concat([...(n.querySelectorAll?.("[data-sc-bots]") || [])]))) { // the Keep / Let go block inside each Sprint card
    const c = (sprintCards[b.id] || []).find((x) => x.sprint.id === slot.dataset.scBots);
    if (c && MB.sprintBots) MB.sprintBots.wire(slot, c.sprint, () => {});
  }
  tickClocks();
  if (MB.lag) { void el.scrollHeight; MB.lag("chat", { patch: Math.round(tm1 - tm0), layout: Math.round(performance.now() - tm1), changed: fresh.length, rows: el.children.length, kb: Math.round(html.length / 1024) }); }
  for (const [id, u, p, focus] of typed) {
    const c = el.querySelector(`.login-form[data-id="${id}"]`);
    if (!c || !c.querySelector(".lf-user")) continue;
    c.querySelector(".lf-user").value = u || "";
    c.querySelector(".lf-pass").value = p || "";
    if (focus) c.querySelector("." + focus.split(" ")[0])?.focus();
  }
  syncSend();
  if (!keepScroll || atBottom) scrollToBottom(); else updateScrollBtn();
}

// Make `el` hold `html` by replacing only the top-level rows that differ (the same rows at the start and at the end stay, with their
// animations, selections and scroll). Returns the new nodes. Falls back to one full replacement when the rows cannot be compared.
function patchChat(el, html) {
  const tpl = document.createElement("template"); // inert: images in it do not load until they are placed
  tpl.innerHTML = html;
  window.MBI18N?.walk(tpl.content); // in Spanish the words on the page are already Spanish: the new rows are put through the same words first, or no row would ever match
  // Blank text between rows (a card's html has a line break between its two top-level pieces) is not a row: it is dropped, or one such card
  // anywhere in the visible chat would make every redraw a full rebuild.
  for (const root of [tpl.content, el]) for (const n of [...root.childNodes]) if (n.nodeType === 3 && !n.nodeValue.trim()) n.remove();
  const next = [...tpl.content.childNodes], cur = [...el.childNodes];
  if (!cur.length || cur.some((n) => n.nodeType !== 1) || next.some((n) => n.nodeType !== 1)) { el.replaceChildren(...next); return next; }
  // A face draws itself with a new numbered id every time (fb1, fb2...): two draws of the same row differ only by that number, so the number is ignored.
  const key = (n) => n.outerHTML.replace(/(id="|url\(#)fb\d+/g, "$1fb");
  const ck = cur.map(key), nk = next.map(key);
  let i = 0;
  while (i < cur.length && i < next.length && ck[i] === nk[i]) i++;
  let c = cur.length, n = next.length;
  while (c > i && n > i && ck[c - 1] === nk[n - 1]) { c--; n--; }
  if (c === i && n === i) return [];
  // The middle: walk the new rows in order and keep an old row that is the same one a few places ahead (a changed row, such as the
  // Edit button moving from the old last message to the new one, does not make the rows after it new).
  const fresh = [];
  let ci = i;
  for (let k = i; k < n; k++) {
    let found = -1;
    for (let j = ci; j < Math.min(c, ci + 8); j++) if (ck[j] === nk[k]) { found = j; break; }
    if (found >= 0) { for (let r = ci; r < found; r++) cur[r].remove(); ci = found + 1; continue; }
    el.insertBefore(next[k], ci < c ? cur[ci] : cur[c] || null);
    fresh.push(next[k]);
  }
  for (let r = ci; r < c; r++) cur[r].remove();
  return fresh;
}

function scrollToBottom() {
  const el = $("messages");
  el.scrollTop = el.scrollHeight;
  updateScrollBtn();
}

function updateScrollBtn() {
  const el = $("messages");
  $("scroll-down").classList.toggle("show", el.scrollHeight - el.scrollTop - el.clientHeight > 80);
}

async function open(id) {
  if (!bot(id)) id = primary()?.id;
  if (!id) return;
  const prevId = activeId;
  if (prevId && prevId !== id) saveDraft(prevId, $("input").value);
  const newPlace = booted && (activeId !== id || !!MB.state.view || $("view").hidden === false);
  if (newPlace && !sysReduced()) pulse("swap", 900);
  activeId = id;
  if (prevId !== id || !$("input").value) { $("input").value = loadDraft(id); autosize(); }
  draftsLive = true;
  delete failed[id]; // looking at it ends a held fail
  woke[id] = Date.now(); // opening a chat wakes the Bot
  if (MB.state.view) { MB.state.view = null; if (location.hash.startsWith("#view=") || location.hash.startsWith("#job/")) history.replaceState(null, "", location.pathname); }
  document.querySelector(".app").classList.add("mobile-main");
  store.set("activeBot", id);
  if (!messages[id]) { const list = await fetchThread(id); messages[id] ??= list; }
  if (roles[id] === undefined) loadRole(id);
  // The chat draws now and again when its task lines, saved lines and Sprint cards arrive (each draw replaces every node in it).
  // open() resolves only after that second draw, so a caller that then finds a message (Today's Open, a chat card) holds a node that stays.
  const tasks = loadTasks(id);
  markRead();
  render();
  if (details.open) openDetails(); // load the new Bot's routines
  if (!$("screen").hidden && screenBotId !== id) openScreen({ big: screenBig });
  MB._emit({ type: "open", id });
  await tasks;
}

function markRead() {
  const b = bot(activeId);
  if (b?.unread && document.hasFocus()) {
    b.unread = false;
    api("POST", `/api/bots/${b.id}/read`).catch(() => {});
  }
}

async function sendText(text, answer) {
  const b = bot(activeId);
  if (!b || !text) return;
  // A typed message: it listens no more and thinks until its first sign of life. An answer to a card is not a new run.
  if (!answer) { endMoment(b.id, "listening"); moment(b.id, "thinking", 45000); }
  try {
    await api("POST", `/api/bots/${b.id}/messages`, { text, answer });
    return true;
  } catch (err) {
    endMoment(b.id, "thinking");
    if (answer) MB.toast(err.message, { kind: "error" });
    else { (failedSends[b.id] ||= []).push({ id: ++failedSendN, text, at: Date.now(), why: err.message }); if (b.id === activeId) render(true); } // the bubble says so; a toast alone is easy to miss
    return false;
  }
}
async function stopActive() {
  if (!bot(activeId)?.working) return;
  try { await api("POST", `/api/bots/${activeId}/stop`); } catch { /* the Bot may have just finished */ }
}
// One button, two jobs: Send, or Stop while the Bot works and the box is empty. Typing something turns it back into Send.
const SEND_ICON = '<path d="M12 19V5M6 11l6-6 6 6"/>', STOP_ICON = '<rect x="7" y="7" width="10" height="10" rx="2" fill="currentColor" stroke="none"/>';
function syncSend() {
  const btn = $("send"), stop = !!bot(activeId)?.working && !$("input").value.trim();
  if (btn.dataset.mode === (stop ? "stop" : "send")) return;
  btn.dataset.mode = stop ? "stop" : "send";
  btn.classList.toggle("stop", stop);
  btn.title = btn.ariaLabel = stop ? "Stop" : "Send";
  btn.querySelector("svg").innerHTML = stop ? STOP_ICON : SEND_ICON;
}

function render(keepScroll) {
  renderSidebar();
  renderChat(keepScroll);
  renderView();
  renderModelBar();
  renderPermBtn();
  renderScreen();
  if (details.open && document.activeElement?.id !== "d-name") renderDetails();
}

// Model and effort picker above the input. Saved on the Bot, so each Bot keeps its own.
const modelLists = {}; // provider id (or harness) -> Promise<[{id, label, efforts}]>
const modelDone = {}; // provider id (or harness) -> the loaded list, for places that cannot wait for the promise
let modelBarKey = "";
const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1);
const isModel = (m, b) => m.id === (b.model || "") || (b.model && m.aliases?.includes(b.model));
// The friendly name the composer shows ("Default model", or the model's label; an unknown id stays as it is).
const modelName = (b) => (b.model ? (modelDone[provKey(b)] || []).find((m) => isModel(m, b))?.label || b.model : "Default model");
function loadModels(key) {
  if (!modelLists[key]) {
    const url = provById(key) ? `/api/providers/${encodeURIComponent(key)}/models` : `/api/harnesses/${encodeURIComponent(key)}/models`;
    modelLists[key] = api("GET", url).catch(() => []);
    modelLists[key].then((l) => { modelDone[key] = l; if (details.open) renderDetails(); });
  }
  return modelLists[key];
}

async function renderModelBar() {
  const first = bot(activeId);
  if (!first) return;
  const list = await loadModels(provKey(first));
  const b = bot(activeId); // re-read: the Bot may have changed while loading
  if (!b || b.id !== first.id || provKey(b) !== provKey(first)) return;
  const key = [b.id, provKey(b), b.model, b.effort, list.length].join("|");
  if (key === modelBarKey) return;
  modelBarKey = key;

  const prov = provById(b.provider);
  const supportsEffort = prov?.supportsEffort !== false;
  const all = supportsEffort ? [...new Set(list.flatMap((m) => m.efforts || []))] : [];
  const models = [{ id: "", label: "Default model", efforts: all }, ...list];
  // A Bot saved with an alias (e.g. "opus") shows as its exact model.
  const isCurrent = (m) => isModel(m, b);
  if (b.model && !list.some(isCurrent)) models.push({ id: b.model, label: b.model, efforts: all });
  const current = models.find(isCurrent);
  const effs = supportsEffort ? (current.efforts || []) : [];
  $("model-select").innerHTML = models.map((m) =>
    `<option value="${esc(m.id)}" ${m === current ? "selected" : ""}>${esc(m.label)}</option>`).join("");
  $("effort-select").innerHTML = ["", ...effs].map((e) =>
    `<option value="${esc(e)}" ${e === (b.effort || "") ? "selected" : ""}>${e ? (e === "xhigh" ? "Extra high" : cap(e)) : "Default effort"}</option>`).join("");
  $("effort-select").hidden = !effs.length;
  $("model-bar").hidden = false;
  syncChips();
}

async function saveModel(patch) {
  const b = bot(activeId);
  if (!b) return;
  try { upsertBot(await api("PATCH", `/api/bots/${b.id}`, patch)); } catch (err) { MB.toast(err.message, { kind: "error" }); }
  renderModelBar();
}

$("model-select").addEventListener("change", async (e) => {
  const b = bot(activeId);
  if (!b) return;
  const list = await loadModels(provKey(b));
  const m = list.find((x) => x.id === e.target.value);
  const supportsEffort = provById(b.provider)?.supportsEffort !== false;
  // Keep the effort only if the provider and new model support it.
  const effort = !supportsEffort || (m && b.effort && !(m.efforts || []).includes(b.effort)) ? null : b.effort;
  saveModel({ model: e.target.value || null, effort });
});
$("effort-select").addEventListener("change", (e) => saveModel({ effort: e.target.value || null }));

// Phone: the same two choices as one quiet line of chips above the message box ("Opus", "Medium"), shown only while the box is focused
// (CSS). A chip opens a sheet of big rows; the choice is written to its select and "change" is sent, so the selects stay the source of truth.
function syncChips() {
  $("model-chips").hidden = $("model-bar").hidden;
  for (const chip of $("model-chips").querySelectorAll(".mc-chip")) {
    const sel = $(chip.dataset.pick), now = sel.selectedOptions[0]?.textContent || "";
    chip.hidden = sel.hidden;
    chip.querySelector(".mc-t").textContent = now;
    chip.setAttribute("aria-label", `${sel.getAttribute("aria-label")}: ${now}`);
  }
}
for (const id of ["model-select", "effort-select"]) $(id).addEventListener("change", syncChips);
// A tap on a chip must not take the focus from the message box first (the row would go away before the tap lands).
$("model-chips").addEventListener("mousedown", (e) => { if (e.target.closest(".mc-chip")) e.preventDefault(); });
$("model-chips").addEventListener("click", (e) => { const c = e.target.closest(".mc-chip"); if (c) openPicker(c); });

const PERM_LABELS = { guarded: "Guarded", balanced: "Balanced", full_auto: "Full Auto" };
const PERM_ICONS = {
  guarded: '<path d="M12 3l7 3v6c0 5-3.5 8-7 9-3.5-1-7-4-7-9V6l7-3z"/><path d="M9.5 11.5h5v3.5h-5z"/><path d="M10.5 11.5V10a1.5 1.5 0 0 1 3 0v1.5"/>',
  balanced: '<path d="M12 3l7 3v6c0 5-3.5 8-7 9-3.5-1-7-4-7-9V6l7-3z"/>',
  full_auto: '<path d="M13 2L4 14h7l-1 8 9-12h-7z"/>',
};
function renderPermBtn() {
  const b = bot(activeId), btn = $("perm-btn");
  if (!btn) return;
  if (!b) { btn.hidden = true; return; }
  const eff = b.permissionMode || b.defaultPermissionMode || "balanced";
  const lbl = MB.t(PERM_LABELS[eff] || "Balanced");
  btn.hidden = false;
  btn.dataset.mode = eff;
  btn.querySelector(".perm-t").textContent = lbl;
  btn.querySelector(".perm-ico").innerHTML = PERM_ICONS[eff] || PERM_ICONS.balanced;
  btn.title = btn.ariaLabel = MB.t("Permissions: {0}", lbl);
}
$("perm-btn")?.addEventListener("click", () => {
  const b = bot(activeId), btn = $("perm-btn");
  if (!b || !btn) return;
  const defMode = b.defaultPermissionMode || "balanced";
  const eff = b.permissionMode || defMode;
  const pickMode = async (v) => {
    await patchBot({ permissionOverride: v === "default" ? null : v });
    renderPermBtn();
    $("input").focus({ preventScroll: true });
  };
  const items = [
    { label: MB.t("Guarded"), value: MB.t("Ask first"), checked: eff === "guarded", attrs: 'data-perm-mode="guarded"', onClick: () => pickMode("guarded") },
    { label: MB.t("Balanced"), value: MB.t("Everyday auto"), checked: eff === "balanced", attrs: 'data-perm-mode="balanced"', onClick: () => pickMode("balanced") },
    { label: MB.t("Full Auto"), value: MB.t("No cards"), checked: eff === "full_auto", attrs: 'data-perm-mode="full_auto"', onClick: () => pickMode("full_auto") },
    "-",
    ...(b.permissionOverride ? [{ label: MB.t("Follow default"), value: MB.t(PERM_LABELS[defMode] || "Balanced"), attrs: 'data-perm-mode="default"', onClick: () => pickMode("default") }] : []),
    { label: MB.t("All Bots default"), attrs: 'data-perm-mode="all"', onClick: () => MB.openSettings(MB._tabs.find((x) => x.id === "approval-rules" || x.id === "rules")?.id || "rules") },
  ];
  MB.menu(btn, items, { title: MB.t("Permissions"), label: MB.t("Permissions"), cls: "k-picker" });
});
// Model and effort: the shared menu (a small list under the button on a laptop, a sheet on a phone).
// The choice is written to its select and "change" is sent, so the selects stay the source of truth.
function openPicker(chip, anchor) {
  const sel = $(chip.dataset.pick), wrap = chip.closest(".composer-wrap"), name = sel.getAttribute("aria-label");
  wrap?.classList.add("picking"); // the chip row stays while its menu is open
  MB.menu(anchor || chip, [...sel.options].map((o) => ({ label: o.textContent, checked: o.selected, attrs: `data-v="${esc(o.value)}"`, onClick: () => {
    if (o.value !== sel.value) { sel.value = o.value; sel.dispatchEvent(new Event("change", { bubbles: true })); }
  } })), { title: name, label: name, cls: "k-picker", onClose: () => { wrap?.classList.remove("picking"); $("input").focus({ preventScroll: true }); } });
}

// The "..." in the chat header: money and the model choices are detail, so they sit in plain rows here, not in the header or the box.
$("chat-more").addEventListener("click", async () => {
  const b = bot(activeId);
  if (!b) return;
  const btn = $("chat-more");
  // What this Bot cost today as Costs shows it: dollars really paid (live voice included) and a plan tag where a plan covered the work. Each piece keeps the payment type it had when it ran.
  const cp = await Promise.race([api("GET", "/api/caps").then((r) => r.bots?.[b.id] || {}).catch(() => ({})), new Promise((r) => setTimeout(() => r({}), 400))]);
  const vToday = +cp.voiceTodayUsd || 0, apiT = +cp.apiTodayUsd || 0, planT = +cp.planTodayUsd || 0;
  const infApi = Math.max(0, apiT - vToday);
  const spent = apiT > 0 ? `${money(apiT)}${planT > 0 ? ` + ${MB.t("plan")}` : ""}` : planT > 0 ? MB.t("plan") : money(0);
  const pick = (id, label) => { const s = $(id); return s.hidden || $("model-bar").hidden ? null
    : { label, value: s.selectedOptions[0]?.textContent || "", attrs: `data-pick="${id}"`, onClick: () => openPicker({ dataset: { pick: id }, closest: () => null }, btn) }; };
  const archiveItem = b.primary ? [] : [{ label: b.hidden ? MB.t("Bring {0} back", b.name) : MB.t("Archive {0}", b.name), attrs: 'data-bot="archive"', onClick: async () => {
    const on = !bot(activeId).hidden;
    if ((await patchBot({ hidden: on })) && on) MB.toast(MB.t("Archived {0}. Its memory is kept and its routines are paused.", b.name));
  } }];
  const lower = [...(MB.exportBotTemplate ? [{ label: MB.exportTemplateLabel(), attrs: 'data-bot="share"', onClick: () => MB.exportBotTemplate(b.id) }] : []), ...archiveItem, ...(b.primary ? [] : [{ label: "Delete", danger: true, attrs: 'data-bot="delete"', onClick: () => deleteBot() }])];
  MB.menu(btn, [{ label: MB.t("Edit Bot"), icon: "edit", attrs: 'data-bot="edit"', onClick: () => editBot(b.id) }, "-",
    { label: "Spent today", value: spent, info: true }, ...(vToday > 0 ? [{ html: costSplit(infApi, vToday, { infNote: planT > 0 ? (infApi > 0 ? "+ plan" : "plan") : "" }), info: true }] : []), pick("model-select", "Model"), pick("effort-select", "Effort"), { label: "Change AI", onClick: () => { Promise.resolve(openDetails()).then(() => setTimeout(() => $("d-ai")?.scrollIntoView({ block: "center" }), 250)); } },
    ...(MB.voice?.pickDialog ? [{ label: MB.t("Voice"), attrs: 'data-bot="voice"', onClick: () => MB.voice.pickDialog(b.id) }] : []),
    ...(b.primary ? [] : b.hidden ? [] : [{ label: `Make ${b.name} my main Bot`, attrs: 'data-bot="main"', onClick: makeMain }]),
    ...(MB.spaces ? [{ label: MB.spaces.t("addTo"), onClick: () => MB.spaces.addDialog("chat", b.id, b.name) }] : []),
    { label: MB.t("About this Bot"), attrs: 'data-bot="about"', onClick: () => openDetails() },
    { label: "Clear chat", icon: "trash", danger: true, attrs: 'data-chat="clear"', onClick: () => MB.removal?.clearChat(b.id) },
    ...(lower.length ? ["-", ...lower] : [])].filter(Boolean), { label: "Chat options", cls: "k-chatmenu" });
});

// Live screen: the Bot's own computer, streamed by voxl. You watch while the Bot works.
// "Take control" hands you the mouse and keyboard and pauses the Bot's screen commands;
// "Give back control" returns it (and answers a waiting handoff with "Done").
// Sizes: beside the chat, big (almost the whole window), or the browser's full screen.
// Phones always get the big view.
let screenTimer = null;
let screenBotId = null; // whose screen is showing
let screenBig = store.get("screenBig") === "1";
// Too narrow to show the chat and the screen side by side: the screen opens big.
const narrow = () => innerWidth < 1000;
// One word for what the Screen is showing: "mine" (you drive), "hands" (the Bot waits for your hands),
// "working" or "idle". The ring, the chip, the sentence and the button all follow it.
function screenMode(b) {
  if (b.control) return "mine";
  if (openHandoff(b.id)) return "hands";
  return b.working ? "working" : "idle";
}
const driveSince = {}; // botId -> when you took control
// True while the server says screens are off (it answers 404). Remembered for a few minutes, so opening the
// panel again does not ask again.
let screenOff = false;
let screenOffAt = 0;
const screenOffText = () => `This Bot's screen is off. Ask whoever runs ${MB.product} to turn screens on.`;

// "What <Bot> is doing": the live status line, then the six most recent Activity rows.
const doing = { items: [], ok: true, timer: null };
async function loadDoing() {
  const id = screenBotId;
  if (!id) return;
  if (!MB._views.some((v) => v.id === "activity")) { doing.ok = false; return renderDoing(); }
  try {
    const r = await api("GET", `/api/activity?bot=${encodeURIComponent(id)}&limit=6`);
    if (id !== screenBotId) return;
    doing.items = r.items || [];
    doing.ok = true;
  } catch { doing.ok = false; }
  renderDoing();
}
const soonDoing = () => { clearTimeout(doing.timer); if (screenBotId) doing.timer = setTimeout(loadDoing, 400); };
// Raw tool text such as `Started: !tool Bash {"command":"git push"}` becomes one plain line, the command in mono.
function plainLine(text) {
  const t = String(text || "");
  const m = /^(.*?)!tool\s+(\S+)\s*([\s\S]*)$/.exec(t);
  if (m) {
    const cmd = /"command"\s*:\s*"((?:[^"\\]|\\.)*)/.exec(m[3]);
    if (!cmd) return esc(toolWords(m[2]));
    let c = cmd[1];
    try { c = JSON.parse(`"${c}"`); } catch { c = c.replace(/\\n/g, " ").replace(/\\(.)/g, "$1"); }
    if (/^git\s+push\b/.test(c.trim())) return esc(MB.t("Publishing changes")); // a developer command, said in plain words
    return `${esc("Ran a command: ")}<span class="mono">${esc(c.replace(/\s+/g, " ").trim())}</span>`;
  }
  const j = /^(.*?)\s*(\{\s*"[\s\S]*)$/.exec(t);
  if (j) return `${j[1] ? esc(j[1].replace(/:$/, "") + ": ") : ""}<span class="mono">${esc(j[2].replace(/\s+/g, " "))}</span>`;
  return esc(t);
}
function renderDoing() {
  const b = bot(screenBotId), el = $("screen-doing");
  el.hidden = !b || !doing.ok;
  if (el.hidden) return;
  const live = b.working && !b.control ? `<div class="step now"><i class="spin"></i><span class="ell">${esc(b.status || "Working")}…</span></div>` : "";
  // The same line several times in a row (for example "You took control of the screen") shows once, with a count and the newest time.
  const runs = [];
  for (const it of doing.items) { const last = runs[runs.length - 1]; if (last && last.it.text === it.text) last.n++; else runs.push({ it, n: 1 }); }
  const rows = runs.map(({ it, n }) => `<div class="step">${IC.check}<span class="ell" title="${esc(it.text)}">${plainLine(it.text)}</span>${n > 1 ? `<span class="sc-n">\u00d7${n}</span>` : ""}<span class="mono">${clockTime(it.at)}</span></div>`).join("");
  el.innerHTML = `<div class="eyebrow">What ${esc(b.name)} is doing</div>${live}${rows || (live ? "" : '<div class="step"><span>Nothing yet.</span></div>')}`;
}

// One layout: above 760 px the left menu is OPEN (words) unless this device chose THIN (icons, the .rail class). The pin in features/shell.js
// writes the choice; the Screen docked beside the chat no longer folds the menu by itself (Rob, Nov 22 2026).
function syncRail() {
  let v = "open";
  try { v = localStorage.getItem("vb-menu") || "open"; } catch { /* storage blocked */ }
  const laptop = innerWidth > 760, appEl = document.querySelector(".app");
  appEl.classList.toggle("rail", laptop && v === "thin");
  appEl.classList.toggle("menu-hidden", laptop && v === "hidden");
}

const screenAutoOrient = () => ((innerWidth <= 760 || (matchMedia("(pointer: coarse)").matches && innerWidth < 1000)) ? "portrait" : "landscape");
let screenOrient = screenAutoOrient(), screenOrientManual = false, screenKbdOpen = false;

function renderScreen() {
  const b = bot(screenBotId);
  const shown = !$("screen").hidden && b;
  document.querySelector(".app").classList.toggle("screen-big", !!shown && (screenBig || narrow() || !!document.fullscreenElement));
  syncRail();
  const mine = !!b?.control;
  renderPill();
  if (!shown) return;
  const off = screenOff;
  const mode = off ? "idle" : screenMode(b), ho = off ? null : openHandoff(b.id), n = esc(b.name);
  if (mine) driveSince[b.id] ||= Date.now(); else delete driveSince[b.id];
  const scr = $("screen");
  scr.style.setProperty("--c", b.color);
  scr.classList.toggle("portrait", screenOrient === "portrait");
  for (const k of ["working", "hands", "mine"]) scr.classList.toggle(k, mode === k);
  // Head: who, and a chip that says the state in words.
  const chip = off ? `<span class="mb-chip mono">OFF</span>` : mine ? `<span class="mb-chip mono info">YOU'RE DRIVING · <span data-since="${driveSince[b.id]}">0:00</span></span>`
    : ho ? `<span class="mb-chip mono warn">NEEDS YOUR ACTION</span>`
    : b.working ? `<span class="mb-chip mono"><i class="live-dot"></i>LIVE</span>` : `<span class="mb-chip mono">IDLE</span>`;
  $("screen-who").innerHTML = `${MB.avatarP(b, 22, { identity: true })}<span class="ell">${n}'s computer</span>${chip}`;
  // Banner above the picture while a handoff waits and you are not driving.
  const banner = $("screen-banner");
  banner.hidden = !(ho && !mine);
  if (!banner.hidden) banner.innerHTML = `${IC.hand}<div class="grow"><b>${n} needs your action.</b> ${esc(ho.question.title || "")}</div><button type="button" class="mb-btn signal sm" id="screen-banner-take">Take control</button>`;
  // Foot: one sentence and one button.
  $("screen-state").innerHTML = off ? `<b>The screen is off on this server.</b> ${n} can still work without it.` : mine ? `<b>You have the mouse and keyboard.</b> ${n} is paused and takes a fresh look when you hand back.`
    : ho ? `<b>${n} is waiting for you.</b> It stopped at a step only you can do.`
    : b.working ? `<b>${n} is working.</b> ${esc(b.status || "")}` : `<b>${n} is idle.</b> You can still use its computer.`;
  const take = $("screen-take");
  take.className = `screen-take mb-btn lg ${mine ? "you on" : ho ? "signal" : "primary"}`;
  take.innerHTML = mine ? (ho ? "Done, hand back" : "Give back control") : `${IC.hand}Take control`;
  take.title = mine ? "Give control back to the Bot" : "Use the mouse and keyboard yourself. The Bot pauses.";
  take.disabled = off && !mine;
  if (off) { take.title = "Screens are off on this server"; take.className = "screen-take mb-btn lg"; }
  $("screen-shield").hidden = mine || off;
  const inFull = !!document.fullscreenElement, showBig = screenBig || inFull; // full screen is the biggest view: the button steps down from it
  $("screen-size").title = showBig ? "Make it smaller" : "Make it big";
  { const l = $("screen-size").querySelector(".sc-lbl"); if (l) l.textContent = MB.t(showBig ? "Smaller" : "Bigger"); }
  $("screen-size").classList.toggle("big", showBig);
  $("screen-size").hidden = narrow();
  $("screen-full").hidden = !document.fullscreenEnabled;
  const isPort = screenOrient === "portrait";
  const orientBtn = $("screen-orient");
  orientBtn.disabled = off;
  orientBtn.title = MB.t(isPort ? "Switch to desktop layout" : "Switch to vertical phone layout");
  orientBtn.setAttribute("aria-label", MB.t(isPort ? "Desktop view" : "Phone view"));
  { const l = orientBtn.querySelector(".sc-lbl"); if (l) l.textContent = MB.t(isPort ? "Desktop view" : "Phone view"); }
  const showKbd = mine && !off && screenKbdOpen;
  $("screen-kbd").hidden = !showKbd;
  const kbdBtn = $("screen-kbd-btn");
  kbdBtn.hidden = !mine || off;
  kbdBtn.setAttribute("aria-pressed", String(!!showKbd));
  renderDoing();
  tickClocks();
}


async function loadScreen(reorient = false) {
  const id = screenBotId;
  const frame = $("screen-frame");
  if (screenOff && Date.now() - screenOffAt < 5 * 60000) { $("screen-msg").textContent = screenOffText(); $("screen-msg").hidden = false; return; }
  try {
    const res = await api("GET", `/api/bots/${id}/screen?orientation=${encodeURIComponent(screenOrient)}${reorient ? "&reorient=1" : ""}`); // starts it, keeps it running, renews control
    const { url } = res;
    if (id !== screenBotId || $("screen").hidden) return;
    if (res.orientation && res.orientation !== screenOrient) { screenOrient = res.orientation; renderScreen(); }
    if (frame.dataset.url !== url) { frame.dataset.url = url; frame.src = url; }
    $("screen-msg").hidden = true;
    if (screenOff) { screenOff = false; renderScreen(); }
  } catch (err) {
    if (id !== screenBotId) return;
    frame.removeAttribute("src"); delete frame.dataset.url;
    const off = err.status === 404; // the server answers 404 when screens are off
    $("screen-msg").textContent = off ? screenOffText() : err.message;
    $("screen-msg").hidden = false;
    if (off) { screenOff = true; screenOffAt = Date.now(); clearInterval(screenTimer); }
    if (off) renderScreen();
  }
}

async function setControl(take) {
  const id = screenBotId;
  if (!id) return;
  if (!take) screenKbdOpen = false;
  try {
    upsertBot(await api("POST", `/api/bots/${id}/control`, { take }));
  } catch (err) {
    $("screen-msg").textContent = err.message;
    $("screen-msg").hidden = false;
  }
  render(true);
  if (take) $("screen-frame").focus();
}

// opts.big: open big (from a handoff card or a link). opts.take: take control right away.
function openScreen(opts = {}) {
  if (details.open) closeDetails(); // one right-hand panel at a time
  if (screenBotId && screenBotId !== activeId && bot(screenBotId)?.control) setControl(false);
  screenBotId = activeId;
  screenOrientManual = false;
  screenOrient = screenAutoOrient();
  if (opts.big) screenBig = true;
  $("screen").hidden = false;
  renderScreen();
  loadScreen(true);
  doing.items = [];
  loadDoing();
  clearInterval(screenTimer);
  screenTimer = setInterval(() => loadScreen(false), 20000);
  if (opts.take && !bot(activeId)?.control) setControl(true);
}
function closeScreen() {
  screenKbdOpen = false;
  if (bot(screenBotId)?.control) setControl(false); // closing gives control back
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  $("screen").hidden = true;
  clearInterval(screenTimer);
  $("screen-frame").removeAttribute("src");
  delete $("screen-frame").dataset.url;
  screenBotId = null;
  renderScreen();
}
// The picture is the remote screen's own page (same site, so we can style it). Its small toolbar floats over the top right corner,
// where a remote window keeps its close button, and it carries a second full screen button. Full screen lives in the header above
// the picture; the picture's toolbar moves to the bottom middle and drops its full screen button, so nothing sits on a corner.
$("screen-frame").addEventListener("load", () => {
  try {
    const d = $("screen-frame").contentDocument;
    if (!d?.head || d.getElementById("mb-corner-free")) return;
    const st = d.createElement("style");
    st.id = "mb-corner-free";
    st.textContent = "#fs-btn{display:none!important}#tools,#tools.touch{top:auto!important;bottom:12px!important;right:auto!important;left:50%!important;transform:translateX(-50%)}";
    d.head.appendChild(st);
  } catch { /* not the same site: leave the picture as it is */ }
});
$("screen-btn").addEventListener("click", () => ($("screen").hidden ? openScreen() : closeScreen()));
$("screen-close").addEventListener("click", closeScreen);
$("screen-take").addEventListener("click", () => setControl(!bot(screenBotId)?.control));
$("screen-banner").addEventListener("click", (e) => { if (e.target.closest("#screen-banner-take")) setControl(true); });
$("screen-shield").addEventListener("click", () => setControl(true)); // one click or tap on the screen takes control
$("screen-size").addEventListener("click", () => {
  if (document.fullscreenElement) { document.exitFullscreen().catch(() => {}); return; } // from full screen, Smaller steps back to the view you came from
  screenBig = !screenBig;
  store.set("screenBig", screenBig ? "1" : "0");
  renderScreen();
});
$("screen-full").addEventListener("click", () => {
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  else $("screen").requestFullscreen?.().catch(() => {});
});
$("screen-orient").addEventListener("click", async () => {
  const id = screenBotId;
  if (!id || screenOff) return;
  const next = screenOrient === "portrait" ? "landscape" : "portrait";
  screenOrientManual = true;
  screenOrient = next;
  renderScreen();
  try {
    const res = await api("POST", `/api/bots/${id}/screen/orientation`, { orientation: next });
    if (id !== screenBotId || $("screen").hidden) return;
    const frame = $("screen-frame");
    if (res.url && frame.dataset.url !== res.url) { frame.dataset.url = res.url; frame.src = res.url; }
    $("screen-msg").hidden = true;
  } catch (err) {
    MB.toast(err.message, { kind: "error" });
  }
});
$("screen-kbd-btn").addEventListener("click", () => {
  screenKbdOpen = !screenKbdOpen;
  renderScreen();
  if (screenKbdOpen) $("screen-kbd-in")?.focus();
});
async function sendScreenInput(payload) {
  const id = screenBotId;
  if (!id) return;
  try {
    await api("POST", `/api/bots/${id}/screen/input`, payload);
  } catch (err) {
    MB.toast(err.message, { kind: "error" });
  }
}
$("screen-kbd-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const inp = $("screen-kbd-in");
  const text = inp.value;
  if (!text) return;
  inp.value = "";
  sendScreenInput({ text });
  inp.focus({ preventScroll: true });
});
$("screen-kbd").addEventListener("click", (e) => {
  const btn = e.target.closest("[data-sk]");
  if (!btn) return;
  sendScreenInput({ key: btn.dataset.sk });
});
addEventListener("resize", () => {
  if (!$("screen").hidden && !screenOrientManual && !screenOff) {
    const auto = screenAutoOrient();
    if (auto !== screenOrient) { screenOrient = auto; loadScreen(true); }
  }
  renderScreen();
});
document.addEventListener("fullscreenchange", renderScreen);
// Esc steps the big view back to the side pane (the browser's own full screen already answers Esc itself).
addEventListener("keydown", (e) => { if (e.key === "Escape" && screenBig && !$("screen").hidden && !narrow() && !document.fullscreenElement && !e.defaultPrevented && !document.querySelector("dialog[open], .mb-sheet, #react-picker, .modal-backdrop:not([hidden])")) { screenBig = false; store.set("screenBig", "0"); renderScreen(); } });
syncRail();
// Leaving the page gives control back, so the Bot isn't left paused.
addEventListener("pagehide", () => {
  if (bot(screenBotId)?.control) {
    navigator.sendBeacon(`/api/bots/${screenBotId}/control`, new Blob([JSON.stringify({ take: false })], { type: "application/json" }));
  }
});

// Live updates
// The line opens before the first load, and events that come before that load is done wait here, so none fall
// in the gap between the first /api/state and the line opening.
let liveQueue = [];
function liveReady() { const q = liveQueue; liveQueue = null; for (const ev of q || []) onLive(ev); }
// Resolves when the line first opens (or after 3 s, so a slow line never holds up the page).
function connect() {
  // pwa.js keeps the line open: it reopens after the phone sleeps, the network changes, or the line goes quiet.
  let first = true, opened;
  const ready = new Promise((r) => { opened = r; setTimeout(r, 3000); });
  MB_live("/api/events", (ev) => (liveQueue ? liveQueue.push(ev) : onLive(ev)), () => {
    if (first) { first = false; return void opened(); }
    // After a reconnect, resync in case events were missed. This keeps the page you are on.
    load(true).then(() => MB._emit({ type: "resync" })).catch(() => {});
  });
  return ready;
}
// Emoji on a message: keep the list the server sent (an empty list clears them).
function applyReactions(botId, id, reactions) {
  const m = (messages[botId] || []).find((x) => x.id === id);
  if (!m) return;
  if (reactions && reactions.length) m.reactions = reactions; else delete m.reactions;
}
function onLive(ev) {
    const e = JSON.parse(ev.data);
    if (e.type === "resync") { MB._emit(e); return void load(true); }
    if (e.type === "message") {
      if (e.held) e.message.held = true;
      for (const j of messageJournals) j.push(e.message);
      const list = messages[e.message.botId];
      const i = list ? list.findIndex((m) => m.id === e.message.id) : -1;
      if (i >= 0) list[i] = e.message; // e.g. an approval card that expired
      else if (list) list.push(e.message);
      if (e.message.role === "bot") delete drafts[e.message.botId];
      // Screen readers: one calm announcement when a Bot's message is complete, never the streamed words.
      if (e.message.botId === activeId && e.message.role === "bot" && !e.held && $("sr-live")) {
        const who = bot(e.message.botId)?.name || "Bot", q = e.message.question;
        $("sr-live").textContent = q && !e.message.text ? `${who} needs your answer: ${q.title}` : `${who}${e.message.error ? " had a problem" : " says"}: ${String(e.message.text || "").replace(/[*_`#|]/g, "").slice(0, 300)}`;
      }
      if (e.message.role === "bot" && /^The (project|sprint) .+ is done\./i.test(e.message.text || "")) { sprintFresh.add(e.message.id); setTimeout(() => loadTasks(e.message.botId), 300); }
      delete failed[e.message.botId]; // a message from or to the Bot ends a held fail
      if (e.message.role === "bot") runMsg[e.message.botId] = e.message;
      if (e.message.role === "bot" && e.message.error) { delete doneLine[e.message.botId]; delete ranAt[e.message.botId]; } // a stop or a failure ends "Done"
      if (e.message.role === "bot" && isFailure(e.message) && !(bot(e.message.botId)?.working)) failed[e.message.botId] = true;
      if (e.message.role !== "user") endMoment(e.message.botId, "thinking");
      journalBotEvent({ type: "message", botId: e.message.botId, bot: e.bot, at: e.message.at });
      if (e.bot) upsertBot(e.bot);
      const from = bot(e.message.botId);
      if (from) from.lastAt = e.message.at;
      if (e.message.botId === activeId) markRead();
    } else if (e.type === "reaction") {
      applyReactions(e.botId, e.messageId, e.reactions);
    } else if (e.type === "bot") {
      journalBotEvent({ type: "bot", id: e.bot.id, bot: e.bot });
      const prev = bot(e.bot.id);
      if (e.bot.working || (prev && (prev.provider !== e.bot.provider || prev.harness !== e.bot.harness))) {
        delete failed[e.bot.id];
      }
      upsertBot(e.bot);
      loadRole(e.bot.id); // a Bot's job title can change with the Bot
    } else if (e.type === "caps") {
      if (details.open && e.botId === activeId) loadCap(activeId).then(() => { if (details.open) renderDetails(); });
    } else if (e.type === "chatCleared") {
      messages[e.botId] = []; delete drafts[e.botId]; delete failed[e.botId];
      render(true);
    } else if (e.type === "botDeleted") {
      journalBotEvent({ type: "botDeleted", id: e.botId });
      bots = bots.filter((b) => b.id !== e.botId);
      forgetBot(e.botId);
      if (activeId === e.botId) return void open(primary()?.id);
    } else if (e.type === "draft") {
      drafts[e.botId] = e.text;
      endMoment(e.botId, "thinking");
    } else if (e.type === "status") {
      journalBotEvent({ type: "status", botId: e.botId, working: e.working, status: e.status });
      const b = bot(e.botId);
      if (b) { b.working = e.working; b.status = plainStatus(e.status); }
      if (e.working) { delete failed[e.botId]; endMoment(e.botId, "thinking"); delete doneLine[e.botId]; delete runMsg[e.botId]; } // a new run clears the old "Done" and held error
      if (!e.working) delete drafts[e.botId];
      if (TOOL_LABEL.test(String(e.status || "")) || !e.working) toolSoon(e.botId); // a tool line is saved before this event: fetch it
    }
    if (e.type === "lanes" && e.botId) loadRole(e.botId); // its job title changed
    MB._emit(e);
    if (["message", "bot", "botDeleted", "chatCleared", "draft", "status", "reaction"].includes(e.type)) {
      // A streamed draft of the open chat only changes its own bubble: no redraw of the whole chat. A draft of another Bot changes nothing on screen.
      if (e.type === "draft") {
        if (e.botId !== activeId) return;
        const row = document.querySelector("#messages [data-draft] .bubble");
        if (row && bot(activeId)?.working && drafts[activeId]) {
          const el = $("messages"), atBottom = el.scrollHeight - el.scrollTop - el.clientHeight < 80;
          row.innerHTML = mdBot(drafts[activeId]);
          if (atBottom) scrollToBottom(); else updateScrollBtn();
          return;
        }
      }
      scheduleRender((e.botId ?? e.message?.botId ?? e.bot?.id) === activeId || e.type === "bot" || e.type === "botDeleted");
    } else renderSidebar(); // badges may change
}
// Live events can come many times a second (a Bot streaming, a Huddle with several Bots). Draw at most about 8 times a second: the first event
// draws at once, the rest of a burst is gathered into one more draw. The chat is rebuilt only when something in it may have changed.
let renderTimer = null, renderAt = 0, renderChatDue = false, renderCost = 0;
function scheduleRender(chatToo) {
  renderChatDue ||= chatToo;
  if (renderTimer) return;
  const wait = Math.max(0, Math.max(120, renderCost * 3) - (Date.now() - renderAt)); // a slow draw (slow phone, long chat) earns a longer rest: the page always keeps most of its time free
  renderTimer = setTimeout(() => {
    renderTimer = null; const t0 = performance.now();
    const chat = renderChatDue; renderChatDue = false;
    chat ? render(true) : (renderSidebar(), renderView(), renderModelBar(), renderPermBtn(), renderScreen());
    if (MB.lag) { const t1 = performance.now(); void document.body.offsetHeight; const lay = performance.now() - t1; if (t1 - t0 + lay > 60) MB.lag("draw", { js: Math.round(t1 - t0), layout: Math.round(lay), chat }); } // how a slow draw splits: our code, or the browser laying the page out
    renderCost = performance.now() - t0; renderAt = Date.now(); // counted from the end of the draw, so slow draws never run back to back
  }, wait);
}

async function load(refresh) {
  // The answer to /api/state is a picture of the server from before it was sent. If the live stream said a Bot was made or deleted while
  // it was on its way, the picture is older than that and would undo it: ask again (up to three times). Whatever came while the last
  // answer was on its way (a Bot made, changed or deleted, a status change, a message's unread mark) is put back over the answer, in
  // the order it came, so a refresh never undoes a live event.
  const seen = [];
  botJournals.add(seen);
  let state;
  try {
    for (let tries = 0; tries < 3; tries++) {
      seen.length = 0;
      state = await api("GET", "/api/state");
      if (!seen.some((x) => x.type === "bot" || x.type === "botDeleted")) break;
    }
  } finally { botJournals.delete(seen); }
  MB.product = state.product || MB.product; // the product's name, from the server (one source)
  MB.saas = state.saas === true;
  for (const b of (state.bots || [])) {
    if (b.working) delete failed[b.id];
  }
  MB._emit({ type: "state", state });
  me = state.me;
  harnesses = state.harnesses;
  defaultHarness = state.defaultHarness;
  providers = Array.isArray(state.providers) ? state.providers : [];
  defaultProvider = state.defaultProvider || null;
  bots = state.bots;
  for (const b of bots) if (b.status) b.status = plainStatus(b.status); // a page opened while a Bot works gets the raw tool line from the server: plain words only
  for (const x of seen) replayBotEvent(x);
  // A Bot that is not in the new list is gone: nothing about it is kept, and nothing about it is asked for.
  for (const m of [messages, drafts, roles, failed, doneLine, ranAt, runMsg, woke, lastState, taskLists, trails, driveSince, fx, just, burst, fxTimer]) for (const id of Object.keys(m)) if (!bot(id)) forgetBot(id);
  // One Bot's messages failing to load must not stop the rest (the page would stay half drawn): keep what it has and carry on.
  // A message that comes while the chats are being fetched is put back over the fetched list (the answer is older than it).
  if (refresh) {
    const live = [];
    messageJournals.add(live);
    try {
      for (const id of Object.keys(messages)) {
        try {
          const fetched = putMessagesBack(await api("GET", `/api/bots/${id}/messages`), live.filter((m) => m.botId === id));
          if (bot(id)) messages[id] = fetched; // a Bot deleted while its chat was being fetched gets nothing back
        } catch { /* the next event or refresh tries again */ }
      }
    } finally { messageJournals.delete(live); }
  }
  // A refresh (after a reconnect) redraws in place; only the first load, or a Bot that is gone, opens a chat.
  if (refresh && bot(activeId)) render(true);
  else await open(activeId);
  prefetchThreads();
  loadSpend();
  loadWaiting();
}

// Events
for (const list of [$("bot-list"), $("hidden-list")]) list.addEventListener("click", (e) => {
  const row = e.target.closest(".bot-row");
  if (row) open(row.dataset.id);
});
$("primary-bot").addEventListener("click", () => open(primary()?.id));

$("messages").addEventListener("click", async (e) => {
  const more = e.target.closest("[data-earlier]");
  if (more) { // keep the reader where they were: the top of what they saw stays put after earlier messages are added
    const el = $("messages"), before = el.scrollHeight - el.scrollTop;
    chatHold[more.dataset.earlier] = true; chatStart[more.dataset.earlier] = Math.max(0, (chatStart[more.dataset.earlier] ?? 0) - 100);
    renderChat(true); el.scrollTop = el.scrollHeight - before; updateScrollBtn();
    return;
  }
  const undo = e.target.closest("[data-undo-memory]");
  if (undo) {
    const chip = undo.closest(".remember-chip");
    const id = activeId;
    undo.disabled = true;
    try {
      await api("POST", "/api/memory/undo", { scope: chip.dataset.scope, raw: chip.dataset.raw });
      savedLines[id] = (savedLines[id] || []).filter((x) => x.raw !== chip.dataset.raw);
      if (id === activeId) renderChat(true);
    } catch (err) { undo.disabled = false; undo.textContent = "Try again"; }
    return;
  }
  const ob = e.target.closest("[data-open-bot]");
  if (ob) { if (bot(ob.dataset.openBot)) open(ob.dataset.openBot); return; }
  const tf = e.target.closest(".tl-fold[data-tools]");
  if (tf) {
    const k = tf.dataset.tools;
    if (toolOpen.has(k)) toolOpen.delete(k); else toolOpen.add(k);
    renderChat(true);
    $("messages").querySelector(`.tl-fold[data-tools="${CSS.escape(k)}"]`)?.focus({ preventScroll: true });
    return;
  }
  const chip = e.target.closest(".steps-chip[data-steps]");
  if (chip) {
    const id = +chip.dataset.steps, on = !stepsOpen.has(id);
    if (on) stepsOpen.add(id); else stepsOpen.delete(id);
    renderChat(true);
    $("messages").querySelector(`.steps-chip[data-steps="${id}"]`)?.focus({ preventScroll: true });
    return;
  }
  const fold = e.target.closest(".receipt[data-fold]");
  if (fold) { // an answered card folds to one line; click to read it again
    const id = +fold.dataset.fold, on = !unfolded.has(id);
    if (on) unfolded.add(id); else unfolded.delete(id);
    fold.closest(".ask").classList.toggle("open", on);
    fold.setAttribute("aria-expanded", String(on));
    return;
  }
  const held = e.target.closest(".rn-toggle[data-held]");
  if (held) {
    const id = +held.dataset.held, on = !heldOpen.has(id);
    if (on) heldOpen.add(id); else heldOpen.delete(id);
    held.setAttribute("aria-expanded", String(on));
    held.title = MB.t(on ? "Hide the reply" : "Show the reply");
    held.closest(".room-note").nextElementSibling?.toggleAttribute("hidden", !on);
    return;
  }
  const pre = e.target.closest("[data-prefill]");
  if (pre) { $("input").value = pre.dataset.prefill; $("input").focus(); autosize(); return; }
  if (e.target.closest("#stop")) return void stopActive();
  const sfRetry = e.target.closest("[data-sf-retry]"), sfDrop = e.target.closest("[data-sf-drop]");
  if (sfRetry || sfDrop) {
    const list = failedSends[activeId] || [], id = +(sfRetry || sfDrop).dataset[sfRetry ? "sfRetry" : "sfDrop"], f = list.find((x) => x.id === id);
    if (!f) return;
    failedSends[activeId] = list.filter((x) => x !== f);
    if (sfRetry) { const ok = await sendText(f.text); if (!ok) return; } else render(true);
    return;
  }
  const retry = e.target.closest('[data-act="retry"]');
  if (retry) {
    const m = messages[activeId]?.find((x) => x.id === +retry.closest(".msg-row").dataset.id);
    if (m && canRetry(m)) {
      const u = lastUserRow(m);
      // A plain request (a review, a comment, a file) is run again by the server from its stored original; the app never sends the plain line.
      if (u && u.kind) api("POST", `/api/bots/${m.botId}/messages/${u.id}/again`).catch((e) => MB.toast(e.message || "Couldn't try again."));
      else sendText(lastUserText(m));
    }
    return;
  }
  if (e.target.closest("#watch")) return void openScreen();
  const copy = e.target.closest('[data-act="copy"]');
  if (copy) {
    const m = messages[activeId]?.find((x) => x.id === +copy.closest(".msg-row").dataset.id);
    if (m) {
      Promise.resolve().then(() => navigator.clipboard.writeText(m.text)).then(() => copyTick(copy), () => MB.toast("Couldn't copy. Select the text and copy it by hand."));
    }
    return;
  }
  if (e.target.closest(".open-screen")) return void openScreen({ big: true, take: true });
  const lf = e.target.closest(".lf-save, .lf-cancel");
  if (lf) return void submitLoginForm(lf.closest(".login-form"), lf.classList.contains("lf-cancel"));
  const opt = e.target.closest(".option");
  if (!opt) return;
  const card = opt.closest(".question");
  const m = messages[activeId]?.find((x) => x.id === +card.dataset.id);
  if (!m || m.question.picked != null) return;
  m.question.picked = +opt.dataset.k;
  MB.answered(m.botId || activeId);
  render(true);
  sendText(m.question.options[m.question.picked], { messageId: m.id, option: m.question.picked });
});

document.querySelector(".composer-plus").addEventListener("click", () => {
  if (MB._attach) MB._attach(activeId); else MB.toast("Attaching files isn't available yet.");
});

// The message box grows to 6 lines. Enter sends, Shift+Enter makes a new line.
// On a touch screen Enter makes a new line, because there is no Shift key.
function autosize() {
  const el = $("input");
  el.style.height = "auto";
  el.style.height = el.scrollHeight + "px";
  $("send").classList.toggle("ready", !!el.value.trim());
  syncSend();
}
$("input").addEventListener("input", () => { autosize(); saveDraft(activeId, $("input").value); });
window.MB_flushDraft = () => { if (draftsLive) saveDraft(activeId, $("input").value); }; // the signed-out banner calls this before it signs in in the same window
addEventListener("pagehide", () => { if (draftsLive) saveDraft(activeId, $("input").value); }); // before the first chat has opened the box is empty, and that must not wipe a saved draft
let draftsLive = false;
$("input").addEventListener("focus", autosize);
$("input").addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.shiftKey || e.isComposing || matchMedia("(pointer: coarse)").matches) return;
  e.preventDefault();
  $("composer").requestSubmit();
});

$("composer").addEventListener("submit", (e) => {
  e.preventDefault();
  const text = $("input").value.trim();
  // The Send button reads "Stop" while the Bot works and the box is empty. Enter alone (no button pressed) never stops it.
  if (!text && e.submitter && $("send").dataset.mode === "stop") return void stopActive();
  if (!text) return;
  const qt = MB.quote ? MB.quote.take(`bot:${activeId}`, text.length) : null; // quoted words go first, as lines the Bot reads
  $("input").value = "";
  saveDraft(activeId, "");
  autosize();
  const go = $("send");
  go.classList.remove("sent"); void go.offsetWidth; go.classList.add("sent");
  setTimeout(() => go.classList.remove("sent"), 600);
  sendText(qt && qt.prefix ? qt.prefix + text : text);
});
// While you type to a Bot it listens; leave the box or send and it goes back.
$("input").addEventListener("input", () => {
  if (!activeId) return;
  if ($("input").value.trim()) { if (fx[activeId] !== "listening" && fx[activeId] !== "thinking") moment(activeId, "listening"); }
  else endMoment(activeId, "listening");
});
$("input").addEventListener("blur", () => { if (activeId) endMoment(activeId, "listening"); });

// New Bot window
const COLORS = ["#3b82f6", "#4cc06a", "#8b5cf6", "#e64a9c", "#4fb5a5", "#2bb3d9", "#6b5cf0", "#e5484d", "#9a6b3f", "#c9d43b", "#f5f5f5", "#7a7a7a"]; // the 12 Blocks swatches (server: looks::BLOCKS_COLORS); amber and orange mean "needs you"
const nb = { color: COLORS[0], shape: "visor", temper: null, harness: "claude", provider: null, model: null, exact: false };
const pickOne = (a) => a[Math.floor(Math.random() * a.length)];

// The row of 8 tempers: each is a small live face that moves the way that temper does. null means "follows the shape".
const temperRow = (b, attr, current, size) => TEMPERS.map((t) =>
  `<button type="button" class="tp-btn ${t === current ? "on" : ""}" ${attr}="${t}" title="${TEMPER_NAME[t]}" aria-label="${TEMPER_NAME[t]}" aria-pressed="${t === current}">${faceHtml(b, size, "idle", { temper: t, still: false, dot: false, fixed: true })}<span>${TEMPER_NAME[t]}</span></button>`).join("");

function renderNewBot() {
  const me = { id: "nb", color: nb.color, shape: nb.shape };
  $("nb-preview").innerHTML = faceHtml(me, window.matchMedia("(max-width: 760px)").matches ? 44 : 64, "idle", { temper: nb.temper || TEMPER_OF[nb.shape], fixed: true, big: true });
  $("nb-shapes").innerHTML = SHAPE_ORDER.map((s) =>
    `<button type="button" class="nb-shape ${s === nb.shape ? "on" : ""}" data-shape="${s}" title="${s}" aria-label="${s}" aria-pressed="${s === nb.shape}">${faceHtml({ id: "nb", color: nb.color, shape: s }, 32, "idle", { still: true, dot: false, fixed: true })}</button>`).join("");
  $("nb-colors").innerHTML = COLORS.map((c) =>
    `<button type="button" class="nb-color ${c === nb.color ? "on" : ""}" data-color="${c}" style="background:${c}" title="Colour" aria-label="Colour ${c}" aria-pressed="${c === nb.color}"></button>`).join("");
  $("nb-tempers").innerHTML = temperRow(me, "data-temper-pick", nb.temper || TEMPER_OF[nb.shape], 30);
  const list = harnesses.length ? harnesses : Object.keys(HARNESS_NAMES);
  $("nb-harness").innerHTML = providers.length ? providerOptions(nb.provider) : list.map((h) =>
    `<option value="${h}" ${h === nb.harness ? "selected" : ""}>${HARNESS_NAMES[h] || h}</option>`).join("");
  // With providers the choice is cards (the select stays, hidden, in step with them); without, the plain select.
  $("nb-harness").hidden = providers.length > 0;
  $("nb-ai").hidden = !providers.length;
  if (providers.length) $("nb-ai").innerHTML = aiPicker("nb", nb.provider, nb.model, nb.exact);
  $("nb-bill").hidden = true;
  const cur = providers.length ? provById(nb.provider) : null;
  $("nb-more-val").textContent = cur ? aiName(cur) : "";
  $("nb-create").disabled = false; // filled from the start; a missing name is said when you press it
}

function openNewBot() {
  const okAi = (p) => p && p.ready && !aiHidden(p);
  const firstReady = (okAi(provById(defaultProvider)) ? defaultProvider : providers.find(okAi)?.id) || null;
  Object.assign(nb, { color: pickOne(COLORS), shape: pickOne(SHAPE_ORDER), temper: null, harness: defaultHarness, provider: firstReady, model: null, exact: false });
  delete aiSeen.nb;
  $("nb-name").value = "";
  $("nb-error").hidden = true;
  document.dispatchEvent(new Event("mb:newbot")); // the job fields start empty every time
  $("nb-more").open = providers.length > 0 && !firstReady; // folded, unless no AI is ready: then the choice must be seen
  renderNewBot();
  $("nb").hidden = false;
  $("nb-name").focus();
}
const closeNewBot = () => { $("nb").hidden = true; };

// The plus in the Chats title opens a menu of what to start (features/chatmenu.js); New Bot is one of its rows.
$("nb-close").addEventListener("click", closeNewBot);
$("nb-cancel").addEventListener("click", closeNewBot);
$("nb").addEventListener("mousedown", (e) => { if (e.target === $("nb") && $("ai-add").hidden) closeNewBot(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("nb").hidden && $("ai-add").hidden) closeNewBot(); });
$("nb-name").addEventListener("input", () => { $("nb-error").hidden = true; });
$("nb-form").addEventListener("click", (e) => {
  const t = e.target.closest("[data-shape], [data-color], [data-temper-pick]");
  if (!t) return;
  if (t.dataset.temperPick) nb.temper = t.dataset.temperPick;
  if (t.dataset.shape) nb.shape = t.dataset.shape;
  if (t.dataset.color) nb.color = t.dataset.color;
  const keep = t.dataset.shape ? `[data-shape="${t.dataset.shape}"]` : t.dataset.color ? `[data-color="${t.dataset.color}"]` : `[data-temper-pick="${t.dataset.temperPick}"]`;
  renderNewBot();
  $("nb-form").querySelector(keep)?.focus({ preventScroll: true }); // keyboard focus stays where it was
});
// A temper button plays its own move once on the preview face (hover, focus or tap). No loop; nothing under reduced motion.
function playTemper(btn) {
  const t = btn?.dataset.temperPick || btn?.dataset.temperSet;
  if (!t || reduced()) return;
  const fw = (btn.closest("#nb-form") ? $("nb-preview") : $("details").querySelector(".d-head"))?.querySelector(".fw");
  if (!fw) return;
  fw.style.setProperty("--poke", `poke-${POKE[t]}`);
  fw.style.setProperty("--tempo", TEMPO[t]);
  fw.classList.remove("poking");
  void fw.offsetWidth;
  fw.classList.add("poking");
}
for (const root of ["nb-form", "details"]) {
  $(root).addEventListener("pointerover", (e) => { const b = e.target.closest(".tp-btn"); if (b && !b.contains(e.relatedTarget)) playTemper(b); });
  $(root).addEventListener("focusin", (e) => { const b = e.target.closest?.(".tp-btn"); if (b) playTemper(b); });
  $(root).addEventListener("click", (e) => { const b = e.target.closest(".tp-btn"); if (b) setTimeout(() => playTemper(b), 30); });
}
$("nb-harness").addEventListener("change", (e) => {
  if (providers.length) { if (nb.provider !== e.target.value) Object.assign(nb, { provider: e.target.value, model: null, exact: false }); renderNewBot(); } else nb.harness = e.target.value;
});
// The AI cards in New Bot: a ready card picks that AI; one that is not set up only shows its reason (there is no key screen to send you to).
$("nb-ai").addEventListener("click", (e) => {
  const setup1 = e.target.closest("[data-ai-setup]"); if (setup1) return void openAiAdd("nb", setup1.dataset.aiSetup);
  if (e.target.closest("[data-ai-add]")) return void openAiAdd("nb");
  const card = e.target.closest("[data-ai]"), tier = e.target.closest("[data-ai-tier]");
  if (card) {
    if (card.classList.contains("off")) return;
    if (nb.provider !== card.dataset.ai) Object.assign(nb, { provider: card.dataset.ai, model: null, exact: false });
    $("nb-harness").value = nb.provider;
    renderNewBot();
    $("nb-ai").querySelector(`[data-ai="${nb.provider}"]`)?.focus({ preventScroll: true });
  } else if (tier) { nb.model = tier.dataset.aiTier; renderNewBot(); $("nb-ai").querySelector(`[data-ai-tier="${tier.dataset.aiTier}"]`)?.focus({ preventScroll: true }); }
  else if (e.target.closest("[data-ai-exact]")) { nb.exact = !nb.exact; renderNewBot(); $("nb-model")?.focus({ preventScroll: true }); }
});
$("nb-ai").addEventListener("change", (e) => { if (e.target.id === "nb-model") { nb.model = e.target.value || null; renderNewBot(); } });

// "Add a plan or key": a small dialog over New Bot (and the Bot details sheet). Two ways: paste an API key, or sign in to a plan on the server's computer.
// The key goes to the server and is never drawn into the page: the box is emptied as soon as it is sent.
const aia = { pre: "nb", mode: "pick", id: null, busy: false, rm: false, msg: "" };
const aiKeyProvs = () => providers.filter((p) => p.apiKey && !p.local && !aiHidden(p));
const aiPlanProvs = () => providers.filter((p) => !p.apiKey && !p.local && !aiHidden(p));
const aiKeysInApp = () => !providers.some((p) => p.keysInApp === false); // false when the server has no encryption key
const aiShort = (p) => aiName(p).replace(/\s+(key|plan)$/i, "");
const AI_LOGIN = { claude: "claude login", codex: "codex login" };
let aiaPoll = 0, aiaGen = 0;
async function aiaPlanStart(id) {
  if (aia.busy) return;
  const gen = ++aiaGen;
  aia.busy = true; aia.msg = "Starting..."; renderAiAdd();
  try {
    const r = await api("POST", `/api/providers/${encodeURIComponent(id)}/signin`);
    aia.busy = false;
    if (gen !== aiaGen || $("ai-add").hidden) { api("POST", `/api/providers/${encodeURIComponent(id)}/signin/cancel`).catch(() => {}); return; }
    aia.signin = { id, url: r.url, deviceCode: r.deviceCode, needsCode: !!r.needsCode, sent: false };
    aia.msg = ""; renderAiAdd(); aiaWatch(id, gen);
  } catch (err) { aia.busy = false; if (gen === aiaGen) { aia.msg = err.message || "Couldn't start the sign-in."; renderAiAdd(); } }
}
function aiaWatch(id, gen) {
  clearInterval(aiaPoll);
  let inflight = false;
  aiaPoll = setInterval(async () => {
    if (gen !== aiaGen || $("ai-add").hidden || !aia.signin) return clearInterval(aiaPoll);
    if (inflight) return;
    inflight = true;
    try {
      const r = await api("GET", `/api/providers/${encodeURIComponent(id)}/signin/status`);
      if (gen !== aiaGen) return;
      if (r.status === "done") { clearInterval(aiaPoll); aia.signin = null; try { await aiaUpdate(); } catch {} MB.toast("Signed in"); if (aia.pre === "nb" && provById(id)?.ready) Object.assign(nb, { provider: id, model: null, exact: false }); closeAiAdd(); }
      else if (r.status === "ended") { clearInterval(aiaPoll); aia.signin = null; aia.msg = /timed out/i.test(r.note || "") ? "The sign-in timed out. Start again." : "The sign-in stopped. Start again."; renderAiAdd(); }
    } catch {} finally { inflight = false; }
  }, 2000);
}
async function aiaPlanSend() {
  const v = $("aia-code")?.value.trim();
  if (!v) { aia.msg = "Paste the code first."; return renderAiAdd(); }
  if (aia.signin.sent) return;
  aia.signin.sent = true; aia.msg = "Checking the code...";
  const m = $("aia-msg"); if (m) m.textContent = aia.msg;
  const sb = $("aia-body").querySelector("[data-aia=plan-send]"); if (sb) sb.disabled = true;
  try { await api("POST", `/api/providers/${encodeURIComponent(aia.signin.id)}/signin/code`, { code: v }); }
  catch (err) { aia.signin.sent = false; aia.msg = err.message || "That code didn't work."; renderAiAdd(); }
}
function openAiAdd(pre, setupId) {
  Object.assign(aia, { pre, mode: "pick", id: null, busy: false, rm: false, msg: "", signin: null });
  $("ai-add").hidden = false;
  const p = setupId && provById(setupId);
  if (p?.local) aia.mode = "local";
  else if (p && p.apiKey && aiKeysInApp()) return void aiKeyViaSettings(pre); // a key is pasted in Settings > AI accounts (it works out the service), then we come back
  else if (p && p.apiKey) { aia.mode = "server"; aia.id = p.id; }
  else if (p) aia.mode = "plan";
  renderAiAdd();
  if (p && p.plan && p.signedIn === false) aiaPlanStart(p.id);
}
// One flow for adding an AI by key: leave this sheet for Settings > AI accounts (paste any key), and when it connects come back
// to the Bot (or the New Bot sheet) with the new AI ready to pick.
let aiReturn = null;
function aiKeyViaSettings(pre) {
  aiReturn = { pre, id: pre === "d" ? activeId : null };
  clearInterval(aiaPoll); aiaCancel(); aia.signin = null;
  $("aia-body").innerHTML = ""; $("ai-add").hidden = true;
  if (pre === "nb") $("nb").hidden = true; // kept as it is, shown again on the way back
  MB.openSettings("ai");
  setTimeout(() => $("ap-key")?.focus({ preventScroll: true }), 400);
}
// Settings > AI accounts calls these: where the person came from (a name for the Back button), and a key that just connected.
const aiReturnName = () => (aiReturn && MB.state.view !== "settings" ? (aiReturn = null) : aiReturn ? (aiReturn.pre === "d" ? bot(aiReturn.id)?.name || "" : MB.t("New Bot")) : null);
const aiBack = async (provId) => {
  const r = aiReturn; aiReturn = null;
  if (!r) return;
  try { providers = await api("GET", "/api/providers"); } catch { /* the list comes with the next update */ }
  if (r.pre === "nb") {
    await open(activeId || primary()?.id);
    if (provId && provById(provId)?.ready) Object.assign(nb, { provider: provId, model: null, exact: false });
    renderNewBot(); $("nb").hidden = false; $("nb-name").focus({ preventScroll: true });
    return;
  }
  await open(r.id);
  if (!details.open) $("details-btn").click();
  const p = provById(provId), b = bot(r.id);
  if (p && p.ready && b && p.id !== b.provider) { details.pendingAi = { id: b.id, to: p.id }; renderDetails(); $("details").querySelector("[data-ai-go]")?.focus(); }
};
function aiaCancel() { aiaGen++; if (aia.signin) api("POST", `/api/providers/${encodeURIComponent(aia.signin.id)}/signin/cancel`).catch(() => {}); }
function closeAiAdd() {
  clearInterval(aiaPoll); aiaCancel(); aia.signin = null;
  const k = $("aia-key");
  if (k) k.value = "";
  $("aia-body").innerHTML = "";
  $("aia-body").onclick = $("aia-body").onkeydown = null;
  $("ai-add").hidden = true;
  if (!$("nb").hidden) renderNewBot();
  if (details.open) renderDetails();
  $(aia.pre === "nb" ? "nb-ai" : "d-ai")?.querySelector("[data-ai-add]")?.focus({ preventScroll: true });
}
function aiaErr(text) { const e = $("aia-err"); if (!e) return; e.textContent = text || ""; e.hidden = !text; }
function renderAiAdd() {
  const body = $("aia-body");
  let focus = null;
  if (aia.mode === "server") {
    body.innerHTML = `<button type="button" class="mb-btn ghost aia-back" data-aia="back">Back</button><p class="aia-lead">To add an API key, set it on the server. Do it once on the server's computer, then come back and check.</p>
      <div class="aia-plan"><div class="aia-s">Paste your key when it asks, then run:</div>
        <code class="aia-cmd">read -rs K &amp;&amp; printf '%s' "$K" | sudo systemd-creds encrypt --name=deepseek_api_key - /etc/credstore.encrypted/superbot-deepseek.cred; unset K</code>
        <div class="aia-s">Use the name anthropic_api_key or openrouter_api_key for those services. Then turn on the matching LoadCredentialEncrypted= line (sudo systemctl edit --full botd) and restart (sudo systemctl restart botd). Steps are in docs/providers.md.</div></div>
      <div class="aia-msg" id="aia-msg" role="status">${esc(aia.msg)}</div>
      <button type="button" class="mb-btn primary aia-save" data-aia="check">Check again</button>`;
    focus = "[data-aia=check]";
  } else if (aia.mode === "local" && MB.localModels) {
    MB.localModels.mount(body, {
      back: () => { aia.mode = "pick"; body.onclick = body.onkeydown = null; renderAiAdd(); },
      saved: async (r, msg) => {
        body.onclick = body.onkeydown = null;
        await aiaUpdate(r);
        if (aia.pre === "nb" && provById("local")?.ready) Object.assign(nb, { provider: "local", model: null, exact: false });
        MB.toast(msg); closeAiAdd();
      },
    });
    return;
  } else if (aia.mode === "pick") {
    body.innerHTML = `<p class="aia-lead">How do you want to connect an AI?</p>
      <button type="button" class="aia-choice" data-aia="key"><span class="aia-t">Add an API key</span><span class="aia-s">Pay per use. Paste a key you already have.</span></button>
      <button type="button" class="aia-choice" data-aia="plan"><span class="aia-t">Use a plan</span><span class="aia-s">No extra cost. Sign in to a plan you already pay for.</span></button>${MB.localModels && providers.some((p) => p.local) ? `<button type="button" class="aia-choice" data-aia="local"><span class="aia-t">${esc(MB.localModels.t("title"))}</span><span class="aia-s">${esc(MB.localModels.t("tile"))}</span></button>` : ""}`;
    focus = "[data-aia=key]";
  } else if (aia.mode === "key") {
    const list = aiKeyProvs();
    if (!list.some((p) => p.id === aia.id)) aia.id = list[0]?.id || null;
    const p = provById(aia.id);
    const where = !p ? "" : p.keySource === "app" ? "A key is saved in this app." : p.keySource === "server" ? "A key is already set on the server." : "No key yet.";
    body.innerHTML = `<button type="button" class="mb-btn ghost aia-back" data-aia="back">Back</button>
      ${list.length ? `<div class="aia-provs" role="group" aria-label="Which service">${list.map((x) => `<button type="button" class="aia-prov ${x.id === aia.id ? "on" : ""}" data-aia-prov="${esc(x.id)}" aria-pressed="${x.id === aia.id}">${esc(aiShort(x))}</button>`).join("")}</div>
        <div class="aia-where">${esc(where)}</div>
        <label class="aia-field"><span>Paste your key</span>
          <span class="aia-keyrow"><input id="aia-key" type="password" name="aia-key" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" aria-describedby="aia-err" />
          <button type="button" class="mb-btn aia-show" data-aia="show" aria-pressed="false">Show</button></span></label>
        <div class="aia-err" id="aia-err" role="alert" hidden></div>
        <button type="button" class="mb-btn primary aia-save" data-aia="save">Test and save</button>
        ${p?.keySource === "app" ? (aia.rm
          ? `<div class="aia-rm" role="alert"><span>Remove this key from the app?</span><span class="aia-rm-b"><button type="button" class="mb-btn danger" data-aia="rm-yes">Yes, remove</button><button type="button" class="mb-btn" data-aia="rm-no">Keep it</button></span></div>`
          : `<button type="button" class="mb-btn ghost aia-rmbtn" data-aia="rm">Remove key</button>`) : ""}`
        : `<p class="aia-lead">No key services are set up on this server.</p>`}`;
    focus = "#aia-key";
  } else {
    const list = aiPlanProvs().filter((p) => AI_LOGIN[p.harness]);
    const st = aia.signin; // { id, url, deviceCode, needsCode, state }
    if (st) {
      const p = provById(st.id), nm = p ? aiShort(p) : "plan";
      body.innerHTML = `<button type="button" class="mb-btn ghost aia-back" data-aia="plan-back">Back</button>
        <p class="aia-lead">Sign in to ${esc(nm)}</p>
        <ol class="aia-steps">
          <li>Open the sign-in page.<a class="mb-btn primary aia-open" href="${esc(st.url)}" target="_blank" rel="noopener noreferrer">Open sign-in page</a></li>
          ${st.needsCode ? `<li>Sign in, then copy the code the page shows.</li>
          <li><label class="aia-field"><span>Paste the code here</span><input id="aia-code" type="text" autocomplete="off" autocapitalize="off" autocorrect="off" spellcheck="false" /></label>
            <button type="button" class="mb-btn primary aia-save" data-aia="plan-send">Finish sign-in</button></li>`
          : `<li>Enter this code on that page: <code class="aia-cmd">${esc(st.deviceCode || "")}</code></li><li>This page updates by itself when you are done.</li>`}
        </ol>
        <div class="aia-msg" id="aia-msg" role="status">${esc(aia.msg)}</div>`;
      focus = st.needsCode ? "#aia-code" : ".aia-open";
    } else {
      body.innerHTML = `<button type="button" class="mb-btn ghost aia-back" data-aia="back">Back</button>
        <p class="aia-lead">Choose a plan to sign in to.</p>
        ${list.map((p) => `<div class="aia-plan"><div class="aia-plan-h"><span class="aia-t">${esc(aiName(p))}</span><span class="aia-st ${p.ready ? "ok" : ""}">${p.ready ? "Signed in" : p.signedIn === false ? "Sign in needed" : "Not ready"}</span></div>
          <button type="button" class="mb-btn ${p.ready ? "" : "primary"}" data-aia="plan-start" data-aia-id="${esc(p.id)}">${p.ready ? "Sign in again" : "Sign in"}</button></div>`).join("")}
        <div class="aia-msg" id="aia-msg" role="status">${esc(aia.msg)}</div>`;
      focus = "[data-aia=plan-start]";
    }
  }
  body.querySelector(focus)?.focus({ preventScroll: true });
}
async function aiaUpdate(r) {
  providers = Array.isArray(r?.providers) ? r.providers : await api("GET", "/api/providers");
}
async function aiaSave() {
  const p = provById(aia.id), inp = $("aia-key"), btn = $("aia-body").querySelector("[data-aia=save]");
  if (!p || !inp || aia.busy) return;
  const key = inp.value.trim();
  if (!key) { aiaErr("Paste your key first."); return void inp.focus(); }
  aia.busy = true; btn.disabled = true; btn.textContent = "Testing..."; aiaErr("");
  try {
    const r = await api("PUT", `/api/providers/${encodeURIComponent(p.id)}/key`, { key });
    inp.value = "";
    await aiaUpdate(r);
    if (aia.pre === "nb") Object.assign(nb, { provider: p.id, model: null, exact: false });
    MB.toast(`${aiName(provById(p.id) || p)} is ready`);
    aia.busy = false;
    closeAiAdd();
  } catch (err) {
    aia.busy = false; btn.disabled = false; btn.textContent = "Test and save";
    aiaErr(err.message || "That didn't work. Check the key and try again.");
  }
}
async function aiaRemove() {
  const p = provById(aia.id);
  if (!p || aia.busy) return;
  aia.busy = true;
  try {
    const r = await api("DELETE", `/api/providers/${encodeURIComponent(p.id)}/key`);
    await aiaUpdate(r);
    if (nb.provider === p.id && !provById(p.id)?.ready) Object.assign(nb, { provider: providers.find((x) => x.ready && !aiHidden(x))?.id || null, model: null, exact: false });
    aia.rm = false; aia.busy = false;
    MB.toast("Key removed");
    renderAiAdd();
  } catch (err) { aia.busy = false; aia.rm = false; renderAiAdd(); aiaErr(err.message || "Couldn't remove the key."); }
}
async function aiaCheck() {
  if (aia.busy) return;
  aia.busy = true;
  const was = new Set(providers.filter((p) => p.ready).map((p) => p.id));
  try {
    providers = await api("GET", "/api/providers");
    if (aia.mode === "server" && aiKeysInApp()) { aia.mode = "pick"; aia.busy = false; return renderAiAdd(); }
    const now = (aia.mode === "server" ? aiKeyProvs() : aiPlanProvs()).filter((p) => p.ready && !was.has(p.id));
    aia.msg = now.length ? `${now.map(aiName).join(" and ")} is ready.` : "Not ready yet. Run the command on the server's computer, then check again.";
    if (now.length) {
      MB.toast(`${aiName(now[0])} is ready`);
      if (aia.pre === "nb" && !provById(nb.provider)?.ready) Object.assign(nb, { provider: now[0].id, model: null, exact: false });
    }
  } catch (err) { aia.msg = err.message || "Couldn't check. Try again."; }
  aia.busy = false;
  renderAiAdd();
}
$("ai-add").addEventListener("click", (e) => {
  if (e.target === $("ai-add") || e.target.closest("#aia-close, #aia-done")) return closeAiAdd();
  const prov = e.target.closest("[data-aia-prov]");
  if (prov) { aia.id = prov.dataset.aiaProv; aia.rm = false; renderAiAdd(); return void $("aia-body").querySelector(`[data-aia-prov="${aia.id}"]`)?.focus({ preventScroll: true }); }
  const btn = e.target.closest("[data-aia]");
  const a = btn?.dataset.aia;
  if (!a) return;
  if (a === "local") { aia.mode = "local"; aia.msg = ""; renderAiAdd(); }
  else if (a === "key" && aiKeysInApp()) aiKeyViaSettings(aia.pre);
  else if (a === "key" || a === "plan") { aia.mode = a === "key" && !aiKeysInApp() ? "server" : a; aia.rm = false; aia.msg = ""; renderAiAdd(); }
  else if (a === "back") { aia.mode = "pick"; renderAiAdd(); }
  else if (a === "show") {
    const i = $("aia-key"), on = i.type === "password";
    i.type = on ? "text" : "password";
    btn.textContent = on ? "Hide" : "Show"; btn.setAttribute("aria-pressed", String(on));
    i.focus({ preventScroll: true });
  } else if (a === "save") aiaSave();
  else if (a === "rm") { aia.rm = true; renderAiAdd(); $("aia-body").querySelector("[data-aia=rm-no]")?.focus({ preventScroll: true }); }
  else if (a === "rm-no") { aia.rm = false; renderAiAdd(); $("aia-body").querySelector("[data-aia=rm]")?.focus({ preventScroll: true }); }
  else if (a === "rm-yes") aiaRemove();
  else if (a === "check") aiaCheck();
  else if (a === "plan-start") aiaPlanStart(btn.dataset.aiaId);
  else if (a === "plan-send") aiaPlanSend();
  else if (a === "plan-back") { clearInterval(aiaPoll); aiaCancel(); aia.signin = null; aia.msg = ""; renderAiAdd(); }
});
$("ai-add").addEventListener("keydown", (e) => {
  if (e.key === "Escape") { e.stopPropagation(); closeAiAdd(); }
  else if (e.key === "Enter" && e.target.id === "aia-key") { e.preventDefault(); aiaSave(); }
});
$("nb-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const name = $("nb-name").value.trim();
  if (!name) { $("nb-error").textContent = "Give it a name first."; $("nb-error").hidden = false; return void $("nb-name").focus(); }
  $("nb-create").disabled = true;
  try {
    const runs = providers.length && nb.provider ? { provider: nb.provider, ...(nb.model ? { model: nb.model } : {}) } : { harness: nb.harness };
    const b = await api("POST", "/api/bots", { name, color: nb.color, shape: nb.shape, ...runs, ...(nb.temper ? { temper: nb.temper } : {}), intro: true }); // intro: the Bot says hello and asks what it is for
    upsertBot(b);
    if (nb.provider && provById(nb.provider)?.local) setTimeout(() => MB.localModels?.warnOnce(nb.provider, b.name), 60);
    // Modules that added fields to this form save them now (e.g. the soul and lane).
    for (const fn of MB._newBot) try { await fn(b, $("nb-form")); } catch (err) { console.error(err); }
    closeNewBot();
    open(b.id);
  } catch (err) {
    $("nb-error").textContent = err.message;
    $("nb-error").hidden = false;
    $("nb-create").disabled = false;
  }
});

// Bot details: the About sheet, one scrolling page on the right, opened by clicking the name at the top of the chat.
// Order: Its job, On a schedule, What it knows, What you've taught it, Runs on, Computer, other sections, then Hide and Delete.
const ICONS = {
  chevron: '<svg viewBox="0 0 24 24"><path d="M9 6l6 6-6 6"/></svg>',
  plus: '<svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>',
};
const details = { open: false, routines: [], memory: null, taught: null, fold: new Set() }; // memory: { id, lines, total }, taught: { id, n, all }

async function openDetails() {
  details.open = true;
  MB.revisions?.close(); // one right-hand panel at a time
  if (!$("screen").hidden) closeScreen(); // one right-hand panel at a time
  details.routines = [];
  details.memory = null;
  details.taught = null;
  details.cap = null;
  renderDetails();
  const id = activeId;
  const again = () => { if (id === activeId && details.open) renderDetails(); };
  loadCap(id).then(again);
  // Each part loads on its own and quietly stays out when its module is missing.
  (async () => {
    try {
      // Every routine with its schedule in plain words when the Routines module is there, else this Bot's own list.
      let all = null;
      try { all = (await api("GET", "/api/routines")).filter((r) => r.bot_id === id); } catch { /* no routines module */ }
      details.routines = all || await api("GET", `/api/bots/${id}/routines`);
    } catch { /* leave it empty */ }
    again();
  })();
  (async () => {
    try {
      const m = await api("GET", `/api/memory/scope/${encodeURIComponent(id)}`);
      const lines = (m.profile || []).filter((x) => x.kind === "entry" && !x.superseded && (x.text || "").trim());
      if (id === activeId) details.memory = { id, lines: lines.slice(0, 3).map((x) => x.text), total: lines.length };
    } catch { /* no memory module */ }
    again();
  })();
  (async () => {
    try {
      const r = await api("GET", "/api/rules");
      const mine = (r.rules || []).filter((x) => x.botId === id);
      if (id === activeId) details.taught = { id, n: mine.filter((x) => x.decision === "allow" && x.enabled).length, all: mine.length };
    } catch { /* no rules module */ }
    again();
  })();
}
// The Bot's monthly spend cap: { id, capUsd (null = none), spentUsd, waiting }. Missing module: the section stays out.
async function loadCap(id) {
  try { const c = (await api("GET", "/api/caps")).bots?.[id]; details.cap = c ? { id, ...c } : null; } catch { details.cap = null; }
}
const usd = (x) => `$${(+x || 0).toFixed(2)}`;
function capSection(b) {
  const c = details.cap?.id === b.id ? details.cap : null;
  if (!c) return "";
  const has = c.capUsd != null;
  const pct = has ? Math.min(100, Math.round((c.spentUsd / c.capUsd) * 100)) : 0;
  const line = has ? `${usd(c.spentUsd)} of ${usd(c.capUsd)} this month` : `${usd(c.spentUsd)} this month · no cap`;
  const sub = c.waiting ? `Paused at its cap · ${c.waiting} waiting` : "At API prices, subscriptions too";
  return `<div class="d-section"><span>Monthly cap</span>${has ? `<button type="button" class="d-more" id="d-cap-off">No cap</button>` : ""}</div>
    <div class="d-card"><div class="mb-row d-cap"><div class="grow"><div class="d-title">${line}</div><div class="mb-sub ell">${sub}</div>
      <div class="d-cap-split">${(() => { const ia = Math.max(0, (+c.apiUsd || 0) - (+c.voiceUsd || 0)), pl = +c.planUsd || 0; return costSplit(ia, c.voiceUsd, { meters: true, infNote: pl > 0 ? (ia > 0 ? "+ plan" : "plan") : "" }); })()}</div>
      ${has ? `<div class="d-cap-bar" role="meter" aria-label="Spent of the monthly cap" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100"><span style="width:${pct}%"></span></div>` : ""}</div>
      <label class="d-cap-set">$<input id="d-cap" type="number" inputmode="decimal" min="1" max="10000" step="1" placeholder="Set" value="${has ? c.capUsd : ""}" aria-label="Monthly cap in dollars for ${esc(b.name)}" /></label></div></div>`;
}
async function saveCap(v) {
  const id = activeId;
  try { await api("PUT", `/api/bots/${id}/cap`, { capUsd: v }); await loadCap(id); }
  catch (err) { MB.toast(err.message, { kind: "error" }); }
  if (id === activeId && details.open) renderDetails();
}

function closeDetails() { details.open = false; delete aiSeen.d; renderDetails(); }

function renderDetails() {
  const el = $("details");
  const b = bot(activeId);
  el.hidden = !details.open || !b;
  $("details-btn").classList.toggle("on", !el.hidden);
  if (el.hidden) return;
  const toggle = (on, attrs, label) => `<button type="button" class="switch ${on ? "on" : ""}" role="switch" aria-checked="${!!on}" aria-label="${esc(label)}" ${attrs}><span></span></button>`;
  const section = (title, action, body) => `<div class="d-section"><span>${title}</span>${action || ""}</div>${body}`;
  const more = (attrs, label) => `<button type="button" class="d-more" ${attrs}>${label}</button>`;
  const routines = details.routines.length
    ? details.routines.map((r) => `<div class="mb-row"><div class="grow"><div class="d-title ell">${MB.u(r.name)}</div><div class="mb-sub ell">${esc(MB.scheduleText ? MB.scheduleText(r.schedule || r.cron) : (r.schedule || r.cron))}${r.enabled ? "" : " · Paused"}</div></div>
        ${toggle(r.enabled, `data-routine="${r.id}" title="${r.enabled ? "Pause" : "Resume"}"`, `${r.enabled ? "Pause" : "Resume"} ${r.name}`)}</div>`).join("")
    : `<div class="mb-row"><div class="mb-sub">Nothing runs on its own yet.</div></div>`;
  const mode = screenMode(b);
  const awake = b.working || b.control || mode === "hands";
  const mem = details.memory?.id === b.id ? details.memory : null;
  const taught = details.taught?.id === b.id ? details.taught : null;
  const list = harnesses.length ? harnesses : Object.keys(HARNESS_NAMES);
  const prov = provById(b.provider);
  const runsOn = [modelName(b), prov?.supportsEffort !== false && b.effort ? cap(b.effort) : ""].filter(Boolean).join(" · ");
  const taughtText = !taught ? "" : taught.n ? `${taught.n} ${taught.n === 1 ? "thing" : "things"} it no longer asks about` : taught.all ? `${taught.all} ${taught.all === 1 ? "rule" : "rules"} for ${b.name}` : "Nothing yet. When you say stop asking, it lands here.";
  const keep = el.querySelector(".d-body")?.scrollTop || 0;
  const role = roles[b.id] || "";
  // Bot settings: one short list. Each row is a line (name, what it is now, an arrow); a row with more to it opens in place.
  const foldOpen = (id) => details.fold.has(id) || (id === "runs" && details.pendingAi?.id === activeId);
  const row = (id, label, value, body, attrs = "") => {
    const open = !!body && foldOpen(id);
    return `<div class="d-fold ${open ? "open" : ""}" data-fold="${id}"><button type="button" class="d-frow" ${body ? `data-dfold="${id}" aria-expanded="${open}"` : attrs}><span class="d-fl">${label}</span><span class="d-fv ell">${value}</span>${ICONS.chevron}</button>${open ? `<div class="d-fbody">${body}</div>` : ""}</div>`;
  };
  const aiBody = providers.length
    ? `<div class="aic-wrap" id="d-ai">${aiPicker("d", b.provider, b.model, details.exact === b.id, b.id)}${details.pendingAi && details.pendingAi.id === b.id && provById(details.pendingAi.to) ? `<div class="aic-confirm" role="alert"><div>Switch to ${esc(aiName(provById(details.pendingAi.to)))}? Its current conversation starts fresh. Its memory stays.</div><div class="aic-confirm-b"><button type="button" class="mb-btn primary" data-ai-go>Switch</button><button type="button" class="mb-btn" data-ai-keep>Keep ${esc(aiName(prov || provById(details.pendingAi.to)))}</button></div></div>` : ""}
        <select id="d-provider" hidden aria-label="AI for ${esc(b.name)}">${providerOptions(prov?.id)}</select></div>`
    : `<div class="mb-row"><div class="grow"><div class="d-title">${esc(HARNESS_NAMES[b.harness] || b.harness)}</div><div class="mb-sub ell">${esc(runsOn)}</div></div>
        <label class="mb-btn sm d-change">Change<select id="d-harness" aria-label="Runs on">${list.map((h) => `<option value="${h}" ${h === b.harness ? "selected" : ""}>${HARNESS_NAMES[h] || h}</option>`).join("")}</select></label></div>`;
  const runsValue = providers.length && prov ? aiName(prov) : HARNESS_NAMES[b.harness] || b.harness;
  const routinesBody = `<div class="d-card">${routines}</div><div class="d-fnew">${more('data-prefill="Set up a routine to "', `${ICONS.plus}New`)}</div>`;
  const nRoutines = details.routines.length;
  const routinesValue = nRoutines ? `${nRoutines} ${nRoutines === 1 ? "routine" : "routines"}${details.routines.some((r) => !r.enabled) ? " · some paused" : ""}` : "No routines yet";
  const hasNotify = MB._details.some((d) => d.id === "notify");
  const hasOwn = MB._details.some((d) => d.id === "proactive");
  const tuck = MB._details.filter((d) => d.id !== "lane" && d.id !== "notify" && d.id !== "proactive");
  const moreBody = `${mem ? section("What it knows", mem.total ? more(`data-open-memory="${esc(b.id)}"`, `All ${mem.total}${ICONS.chevron}`) : "",
        `<div class="d-card">${mem.lines.length ? mem.lines.map((t) => `<div class="mb-row d-fact"><div class="grow">${esc(t)}</div></div>`).join("") : `<div class="mb-row"><div class="mb-sub">Nothing yet. It remembers what it learns as it works.</div></div>`}</div>`) : ""}
      ${taught ? section("What you've taught it", "", `<div class="d-card"><button type="button" class="mb-row d-link" id="d-taught"><div class="grow d-title">${esc(taughtText)}</div>${ICONS.chevron}</button></div>`) : ""}
      ${section("How it moves", b.temper ? `<button type="button" class="d-more" data-temper-reset>Follow the shape</button>` : "", `<div class="d-card"><div class="tp-row" role="group" aria-label="How ${esc(b.name)} moves">${temperRow(b, "data-temper-set", temperOf(b), 28)}</div></div>`)}
      ${capSection(b)}
      ${tuck.map((d) => `<div class="mb-details" data-section="${d.id}"></div>`).join("")}`;
  el.innerHTML = `
    <div class="d-head" style="--c:${esc(fixColor(b.color))}">${MB.avatarP(b, 30, { big: true, identity: true })}
      <div class="d-who"><input class="d-name" id="d-name" value="${esc(b.name)}" maxlength="60" title="Rename" aria-label="Bot name" spellcheck="false" />
        <div class="d-role ell">${b.primary ? "<span>Your main Bot</span> · " : ""}<span>${esc(role || HARNESS_NAMES[b.harness] || b.harness)}</span></div></div>
      <button class="icon-btn" id="d-menu" title="Edit, archive or delete" aria-label="Edit, archive or delete ${esc(b.name)}" aria-haspopup="menu">${IC.more}</button>
      <button class="icon-btn" id="d-close" title="Close" aria-label="Close">${IC.x}</button>
    </div>
    <div class="d-body about">
      ${MB._details.some((d) => d.id === "lane") ? `<div class="mb-details d-job" data-section="lane"></div>` : ""}
      <div class="d-list">
        ${row("runs", "Runs on", esc(runsValue), aiBody)}
        <div class="d-inherit" data-inherit="${esc(b.id)}" hidden></div>
        ${(() => {
          const labels = { guarded: "Guarded", balanced: "Balanced", full_auto: "Full Auto" };
          const defMode = b.defaultPermissionMode || "balanced";
          const ov = b.permissionOverride || null;
          const eff = b.permissionMode || defMode;
          const permVal = ov ? MB.t(labels[ov] || ov) : `${MB.t(labels[eff] || eff)} · ${MB.t("Default")}`;
          const opts = [
            ["default", `${MB.t("Follow default")} (${MB.t(labels[defMode] || defMode)})`, MB.t("Follows the default mode in Settings > Rules.")],
            ["guarded", MB.t("Guarded"), MB.t("Asks before app edits, sends, posts, deletes, deploys, or spending.")],
            ["balanced", MB.t("Balanced"), MB.t("Runs everyday work automatically; still asks before sends or spending.")],
            ["full_auto", MB.t("Full Auto"), MB.t("Zero approval cards. Never-allow rules and password protection stay active.")],
          ];
          const body = `<div class="pm-list" role="radiogroup" aria-label="${esc(MB.t("Permissions"))}">${opts.map(([k, t, d]) => {
            const on = (ov || "default") === k;
            return `<button type="button" class="pm-opt${on ? " on" : ""}" role="radio" aria-checked="${on}" data-perm-pick="${k}"><span class="pm-dot" aria-hidden="true"></span><span class="pm-txt"><span class="pm-t">${esc(t)}</span><span class="mb-sub">${esc(d)}</span></span></button>`;
          }).join("")}</div>`;
          return row("perm", MB.t("Permissions"), esc(permVal), body);
        })()}
        ${hasView("library") ? row("library", "Library", "", "", 'data-go="library"') : ""}
        <div class="d-fold"><button type="button" class="d-frow d-computer" id="d-computer" title="Open this Bot's screen"><span class="d-fl">Computer</span><span class="d-fv ell">${awake ? (b.control ? "You're driving" : b.working ? esc(b.status || "Working") : "Awake") : "Asleep"}</span>${ICONS.chevron}</button></div>
        ${MB.appsTabs().length ? row("apps", "Apps", "", "", 'data-go="apps"') : ""}
        ${row("routines", "Routines", esc(routinesValue), routinesBody)}
        ${hasOwn ? row("proactive", esc(MB.proactiveRowLabel?.() || "On its own"), esc(MB.proactiveLabel?.(b.id) || ""), '<div class="mb-details" data-section="proactive"></div>') : ""}
        ${hasNotify ? row("notify", "Notifications", "", '<div class="mb-details" data-section="notify"></div>') : ""}
        ${row("more", "More", "", moreBody)}
      </div>
    </div>`;
  for (const d of MB._details) {
    const box = el.querySelector(`.mb-details[data-section="${d.id}"]`);
    if (box) try { d.render(box, b, d); } catch (err) { console.error(err); }
  }
  el.querySelectorAll("[data-inherit]").forEach((x) => MB.inheritMount?.(x));
  el.querySelector(".d-body").scrollTop = keep;
}

async function patchBot(body) {
  try { upsertBot(await api("PATCH", `/api/bots/${activeId}`, body)); render(true); renderDetails(); return true; }
  catch (err) { MB.toast(err.message, { kind: "error" }); return false; }
}

$("details-btn").addEventListener("click", () => (details.open ? closeDetails() : openDetails()));
$("bot-pill").addEventListener("click", () => editBot());
// Changing the AI of a Bot: say what happens first, then apply (the same change the hidden select makes).
async function applyProvider(id) {
  const b = bot(activeId), p = provById(id);
  details.pendingAi = null;
  if (!b || !p || p.id === b.provider) return renderDetails();
  await patchBot({ provider: p.id });
  if (bot(activeId)?.provider === p.id) MB.toast(`${b.name} now runs on ${aiName(p)}. It starts a fresh conversation; what it knows stays.`);
  if (p.local) setTimeout(() => MB.localModels?.warnOnce(p.id, b.name), 60);
}
// The "..." menu of Bot settings: the rarely used actions. Delete asks first.
async function deleteBot(id = activeId) {
  const b = bot(id);
  if (!b || b.primary) return;
  if (await MB.confirm({ title: `Delete ${b.name}?`, body: "Its chat is erased. Its memory, settings and routines are kept for 30 days, and you can bring it back from Settings, Archived (group chats and sharing don't come back). Its files and boards stay in the Library. Costs stay in Costs.", ok: "Delete", danger: true })) {
    try {
      await api("DELETE", `/api/bots/${b.id}`); if (b.id === activeId) closeDetails();
      const undo = async () => { try { await api("POST", `/api/bots/trash/${encodeURIComponent(b.id)}/restore`); } catch (err) { MB.toast(err.message, { kind: "error" }); } };
      if (MB.undoToast) MB.undoToast(MB.t("Deleted {0}", b.name), undo); else MB.toast(MB.t("Deleted {0}", b.name));
    } catch (err) { MB.toast(err.message, { kind: "error" }); }
  }
}
// Any person can change their main Bot at any time: the star, the Home button and every "Talk to" follow it.
async function makeMain() {
  const b = bot(activeId);
  if (!b || b.primary) return;
  try { await api("POST", `/api/bots/${b.id}/main`); MB.toast(`${b.name} is now your main Bot.`); } catch (err) { MB.toast(err.message, { kind: "error" }); }
}
// A face and colour picker for the Change look and New job windows: the same 10 faces and 12 colours as a new Bot.
function lookPickerHtml(st) {
  return `<div class="nb-preview-row" data-look-prev>${faceHtml({ id: "lk", color: st.color, shape: st.shape }, 56, "idle", { fixed: true, big: true })}</div>
    <div class="nb-shapes" data-look-shapes>${SHAPE_ORDER.map((sh) => `<button type="button" class="nb-shape ${sh === st.shape ? "on" : ""}" data-lk-shape="${sh}" title="${sh}" aria-label="${sh}" aria-pressed="${sh === st.shape}">${faceHtml({ id: "lk", color: st.color, shape: sh }, 32, "idle", { still: true, dot: false, fixed: true })}</button>`).join("")}</div>
    <div class="nb-colors" data-look-colors>${COLORS.map((c) => `<button type="button" class="nb-color ${c === st.color ? "on" : ""}" data-lk-color="${c}" style="background:${c}" title="Colour" aria-label="Colour ${c}" aria-pressed="${c === st.color}"></button>`).join("")}</div>`;
}
function wireLook(dlg, st) {
  const area = dlg.querySelector("[data-look-area]");
  const redraw = () => { area.innerHTML = lookPickerHtml(st); };
  redraw();
  area.addEventListener("click", (e) => {
    const sh = e.target.closest("[data-lk-shape]"), c = e.target.closest("[data-lk-color]");
    if (sh) st.shape = sh.dataset.lkShape;
    else if (c) st.color = c.dataset.lkColor;
    else return;
    redraw();
  });
}
// Change a Bot's face and colour. The faces are the same set as a new Bot's; nothing else about it changes.
function changeLook(b) {
  const st = { shape: SHAPE_ORDER.includes(b.shape) ? b.shape : SHAPE_ORDER[0], color: b.color };
  const dlg = MB.dialog({ title: MB.t("Change look"), body: `<div data-look-area></div>`,
    actions: [{ label: MB.t("Cancel") }, { label: MB.t("Save"), kind: "primary", onClick: async () => {
      const body = {};
      if (st.shape !== b.shape) body.shape = st.shape;
      if (st.color !== b.color) body.color = st.color;
      if (Object.keys(body).length) await patchBot(body);
    } }] });
  wireLook(dlg, st);
}
// Give an old Bot a new job: new name, face and colour, and the main Bot reworks it. Its memory stays.
function newJob(b) {
  const st = { shape: SHAPE_ORDER.includes(b.shape) ? b.shape : SHAPE_ORDER[0], color: b.color };
  const dlg = MB.dialog({ title: MB.t("Give {0} a new job", b.name),
    body: `<p class="k-dtext">${esc(MB.t("{0} keeps its memory. Its old routines pause and your main Bot reworks it.", b.name))}</p>
      <p class="mb-sub">${esc(MB.t("Name"))}</p><input class="k-field" id="nj-name" value="${esc(b.name)}" maxlength="60" spellcheck="false" aria-label="${esc(MB.t("Name"))}" />
      <div data-look-area></div>
      <p class="mb-sub">${esc(MB.t("New job"))}</p><textarea class="k-field" id="nj-job" rows="3" maxlength="2000" aria-label="${esc(MB.t("New job"))}"></textarea>`,
    actions: [{ label: MB.t("Cancel") }, { label: MB.t("Rework it"), kind: "primary", onClick: async (el) => {
      const job = el.querySelector("#nj-job").value.trim();
      if (!job) { MB.toast(MB.t("Say what its new job is."), { kind: "error" }); return false; }
      const body = { job, name: el.querySelector("#nj-name").value.trim() || b.name };
      if (st.shape !== b.shape) body.shape = st.shape;
      if (st.color !== b.color) body.color = st.color;
      try { await api("POST", `/api/bots/${b.id}/repurpose`, body); MB.toast(MB.t("Your main Bot is reworking {0}.", body.name)); }
      catch (err) { MB.toast(err.message, { kind: "error" }); return false; }
    } }] });
  wireLook(dlg, st);
}
// One editor for a Bot: face and colour, name, job, how it moves. Saving changes only what was touched; its memory is never erased.
// A new job goes through the same rework the "Give it a new job" window used (the main Bot rewrites its instructions).
function editBot(id) {
  const b0 = bot(id || activeId);
  if (!b0) return;
  const canJob = !b0.primary && !b0.hidden;
  const st = { shape: SHAPE_ORDER.includes(b0.shape) ? b0.shape : SHAPE_ORDER[0], color: b0.color, temper: TEMPERS.includes(b0.temper) ? b0.temper : null };
  const tempers = () => {
    const cur = st.temper || TEMPER_OF[st.shape] || "steady";
    return `<div class="tp-row" role="group" aria-label="${esc(MB.t("How it moves"))}">${temperRow({ id: "eb", color: st.color, shape: st.shape }, "data-eb-temper", cur, 28)}</div>${st.temper ? `<button type="button" class="d-more" data-eb-follow>${esc(MB.t("Follow the shape"))}</button>` : ""}`;
  };
  const dlg = MB.dialog({ title: MB.t("Edit Bot"), body: `<div class="eb">
      <p class="mb-sub">${esc(MB.t("Face and colour"))}</p><div data-look-area></div>
      <p class="mb-sub">${esc(MB.t("Name"))}</p><input class="k-field" id="eb-name" value="${esc(b0.name)}" maxlength="60" spellcheck="false" aria-label="${esc(MB.t("Name"))}" />
      ${canJob ? `<p class="mb-sub">${esc(MB.t("Job"))}</p><textarea class="k-field" id="eb-job" rows="3" maxlength="2000" aria-label="${esc(MB.t("Job"))}" placeholder="${esc(MB.t("New job"))}"></textarea>` : ""}
      <p class="mb-sub">${esc(MB.t("Personality"))}</p><div data-eb-tempers>${tempers()}</div>
      ${MB.voice?.pickerInto ? `<p class="mb-sub">${esc(MB.t("Voice"))}</p><div class="vs-picker" data-eb-voice></div>` : ""}</div>`,
    actions: [{ label: MB.t("Cancel") }, { label: MB.t("Save"), kind: "primary", onClick: async (el) => {
      const b = bot(b0.id) || b0;
      const name = el.querySelector("#eb-name").value.trim() || b.name;
      const job = (el.querySelector("#eb-job")?.value || "").trim();
      const body = {};
      if (name !== b.name) body.name = name;
      if (st.shape !== b.shape) body.shape = st.shape;
      if (st.color !== b.color) body.color = st.color;
      const temperChanged = (st.temper || null) !== (TEMPERS.includes(b.temper) ? b.temper : null);
      try {
        if (job) {
          if (!(await MB.confirm({ title: MB.t("Give {0} a new job", b.name), body: MB.t("{0} keeps its memory. Its old routines pause and your main Bot reworks it.", b.name), ok: MB.t("Rework it") }))) return false;
          await api("POST", `/api/bots/${b.id}/repurpose`, { job, name, ...(body.shape ? { shape: body.shape } : {}), ...(body.color ? { color: body.color } : {}) });
          MB.toast(MB.t("Your main Bot is reworking {0}.", name));
          delete body.name; delete body.shape; delete body.color;
        }
        if (temperChanged) body.temper = st.temper;
        if (Object.keys(body).length) upsertBot(await api("PATCH", `/api/bots/${b.id}`, body));
        render(true); renderDetails();
      } catch (err) { MB.toast(err.message, { kind: "error" }); return false; }
    } }] });
  wireLook(dlg, st);
  // The voice is picked here too, so it never has to be done in the middle of a paid call. A pick is saved as it is made.
  const vh = dlg.querySelector("[data-eb-voice]");
  if (vh) MB.voice.load().then((ok) => { if (ok && vh.isConnected) MB.voice.pickerInto(vh, { botId: b0.id }); });
  const look = dlg.querySelector("[data-look-area]"), tp = dlg.querySelector("[data-eb-tempers]");
  look.addEventListener("click", () => setTimeout(() => { tp.innerHTML = tempers(); }, 0)); // the move faces follow the shape and colour just picked
  tp.addEventListener("click", (e) => {
    const t = e.target.closest("[data-eb-temper], [data-eb-follow]");
    if (!t) return;
    st.temper = t.dataset.ebTemper || null;
    tp.innerHTML = tempers();
    tp.querySelector(st.temper ? `[data-eb-temper="${st.temper}"]` : "[data-eb-temper]")?.focus({ preventScroll: true });
  });
}
function botMenu(btn) {
  const b = bot(activeId);
  if (!b) return;
  MB.menu(btn, [
    { label: MB.t("Edit Bot"), onClick: () => editBot(b.id) },
    ...(MB.spaces ? [{ label: MB.spaces.t("addTo"), onClick: () => MB.spaces.addDialog("chat", b.id, b.name) }, "-"] : []),
    ...(b.primary ? [{ label: "This is your main Bot", info: true }] : b.hidden ? [] : [{ label: `Make ${b.name} my main Bot`, onClick: makeMain }]),
    { label: MB.t("Change look"), onClick: () => changeLook(bot(activeId)) },
    ...(MB.voice?.pickDialog ? [{ label: MB.t("Voice"), onClick: () => MB.voice.pickDialog(b.id) }] : []),
    ...(b.primary || b.hidden ? [] : [{ label: MB.t("Give it a new job"), onClick: () => newJob(bot(activeId)) }]),
    ...(MB.exportBotTemplate ? [{ label: MB.exportTemplateLabel(), onClick: () => MB.exportBotTemplate(b.id) }] : []),
    ...(b.primary ? [] : [{ label: b.hidden ? MB.t("Bring {0} back", b.name) : MB.t("Archive {0}", b.name), onClick: async () => {
      const on = !bot(activeId).hidden;
      if ((await patchBot({ hidden: on })) && on) MB.toast(MB.t("Archived {0}. Its memory is kept and its routines are paused.", b.name));
    } }, "-", { label: "Delete", danger: true, onClick: () => deleteBot() }]),
  ], { label: `Main Bot, archive or delete ${b.name}` });
}
$("details").addEventListener("click", async (e) => {
  if (e.target.closest("#d-computer")) return void openScreen();
  const setup2 = e.target.closest("#d-ai [data-ai-setup]"); if (setup2) return void openAiAdd("d", setup2.dataset.aiSetup);
  if (e.target.closest("#d-ai [data-ai-add]")) return void openAiAdd("d");
  const card = e.target.closest("#d-ai [data-ai]"), tier = e.target.closest("#d-ai [data-ai-tier]");
  if (card) {
    const p = provById(card.dataset.ai), b = bot(activeId);
    if (!p || !b) return;
    if (!p.ready) return;
    details.pendingAi = p.id === b.provider ? null : { id: b.id, to: p.id };
    renderDetails();
    $("details").querySelector(details.pendingAi ? "[data-ai-go]" : `[data-ai="${p.id}"]`)?.focus({ preventScroll: true });
    return;
  }
  if (e.target.closest("#d-ai [data-ai-go]")) return void applyProvider(details.pendingAi?.to);
  if (e.target.closest("#d-ai [data-ai-keep]")) { details.pendingAi = null; return renderDetails(); }
  if (e.target.closest("#d-ai [data-ai-exact]")) { details.exact = details.exact === activeId ? null : activeId; renderDetails(); return void $("d-model")?.focus({ preventScroll: true }); }
  if (tier) return void saveAiModel(tier.dataset.aiTier);
  const t = e.target.closest("button");
  if (!t) return;
  if (t.id === "d-close") return closeDetails();
  if (t.dataset.prefill) { if (narrow() || innerWidth <= 760) closeDetails(); $("input").value = t.dataset.prefill; $("input").focus(); autosize(); return; }
  if (t.dataset.openView) return void MB.openView(t.dataset.openView);
  if (t.dataset.openMemory) return void (MB.memory ? MB.memory.show(t.dataset.openMemory) : MB.openView("memory"));
  if (t.id === "d-taught") return void MB.openSettings(MB._tabs.find((x) => x.id === "approval-rules" || x.id === "rules")?.id);
  if (t.dataset.temperSet) {
    const pick = t.dataset.temperSet;
    await patchBot({ temper: pick });
    $("details").querySelector(`[data-temper-set="${pick}"]`)?.focus({ preventScroll: true }); // keyboard focus stays on the temper just picked
    return;
  }
  if (t.dataset.temperReset != null) return patchBot({ temper: null });
  if (t.id === "d-menu") return void botMenu(t);
  if (t.dataset.dfold) { const id = t.dataset.dfold; if (details.fold.has(id)) details.fold.delete(id); else details.fold.add(id); renderDetails(); return void $("details").querySelector(`[data-dfold="${id}"]`)?.focus({ preventScroll: true }); }
  if (t.dataset.go) { if (narrow() || innerWidth <= 760) closeDetails(); return void (t.dataset.go === "apps" ? openApps() : MB.openView(t.dataset.go)); }
  if (t.id === "d-cap-off") return saveCap(null);
  if (t.dataset.permPick != null) {
    const v = t.dataset.permPick;
    await patchBot({ permissionOverride: v === "default" ? null : v });
    $("details").querySelector(`[data-perm-pick="${v}"]`)?.focus({ preventScroll: true });
    return;
  }
  if (t.dataset.routine) {
    const r = details.routines.find((x) => x.id === t.dataset.routine);
    try { Object.assign(r, await api("PATCH", `/api/routines/${r.id}`, { enabled: !r.enabled })); } catch (err) { MB.toast(err.message, { kind: "error" }); }
    return renderDetails();
  }
});
$("details").addEventListener("change", async (e) => {
  if (e.target.id === "d-harness") return patchBot({ harness: e.target.value });
  if (e.target.id === "d-cap") {
    const v = e.target.value.trim();
    if (!v) return saveCap(null);
    const n = Math.round(+v * 100) / 100;
    if (!(n >= 0.01 && n <= 10000)) { MB.toast("A cap is a dollar amount from $0.01 up to $10,000.", { kind: "error" }); return renderDetails(); }
    return saveCap(n);
  }
  if (e.target.id === "d-model") return saveAiModel(e.target.value);
  if (e.target.id !== "d-provider") return;
  await applyProvider(e.target.value);
});
// A model (Smartest / Balanced / Fastest, or the exact one) for the open Bot; the effort stays only if the model has it.
async function saveAiModel(model) {
  const b = bot(activeId);
  if (!b) return;
  const m = (modelDone[provKey(b)] || []).find((x) => x.id === model);
  const supportsEffort = provById(b.provider)?.supportsEffort !== false;
  await patchBot({ model: model || null, effort: !supportsEffort || (m && b.effort && !(m.efforts || []).includes(b.effort)) ? null : b.effort || null });
}
$("details").addEventListener("keydown", (e) => { if (e.target.id === "d-name" && e.key === "Enter") e.target.blur(); });
$("details").addEventListener("focusout", (e) => {
  if (e.target.id !== "d-name") return;
  const name = e.target.value.trim();
  if (name && name !== bot(activeId)?.name) patchBot({ name });
  else e.target.value = bot(activeId)?.name ?? "";
});
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && details.open && $("nb").hidden && !document.querySelector(".pol-pal:not([hidden])")) closeDetails(); });
// Esc closes the Bot's screen, unless a window or the command bar is open or you are driving it.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.defaultPrevented || $("screen").hidden) return;
  if (document.querySelector(".modal-backdrop:not([hidden]), .pol-pal:not([hidden])")) return;
  if (bot(screenBotId)?.control) return;
  closeScreen();
});

// Esc stops the Bot's run, from the message box or from the chat itself, when nothing else is open that Esc should close first.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.defaultPrevented || !bot(activeId)?.working) return;
  const a = document.activeElement;
  if (a && a !== document.body && a.id !== "input" && !$("messages").contains(a)) return;
  if (document.querySelector(".modal-backdrop:not([hidden]), .pol-pal:not([hidden])") || details.open || !$("screen").hidden || MB.state.view) return;
  e.preventDefault();
  stopActive();
});

$("hidden-btn").addEventListener("click", () => { showHidden = !showHidden; renderSidebar(); });
$("search-btn").addEventListener("click", () => MB.openPalette());
if (/Mac|iPhone|iPad/.test(navigator.platform || "")) $("search-btn").title = "Ask or search (⌘K)";
$("messages").addEventListener("scroll", updateScrollBtn);
$("scroll-down").addEventListener("click", () => $("messages").scrollTo({ top: $("messages").scrollHeight, behavior: "smooth" }));
window.addEventListener("focus", () => { markRead(); renderSidebar(); });

// A link to "#screen=<Bot id>" (Slack sends one with handoffs) opens that Bot's screen, big.
async function openFromLink() {
  // "#bot=<Bot id>" opens that Bot's chat (a tapped notification uses it).
  const chat = location.hash.match(/^#bot=([\w-]+)/)?.[1];
  if (chat && bot(chat)) { history.replaceState(null, "", location.pathname); if (MB.state.view) MB.state.view = null; await open(chat); document.querySelector(".app")?.classList.add("mobile-main"); return; }
  const id = location.hash.match(/^#screen=([\w-]+)/)?.[1];
  if (!id || !bot(id)) return;
  history.replaceState(null, "", location.pathname);
  await open(id);
  openScreen({ big: true });
}
addEventListener("hashchange", () => { openFromLink(); MB._fromHash(); });

// Start once every feature script has registered (they load after this file).
// Landing: no address opens Today (the page with id "waiting") on a first visit and after more than two hours away:
// Today is the home of the approved look. Back within two hours, the last chat opens.
const LAST_SEEN = "mb.lastSeen"; // index.html reads this key too, for its cold start mark
const touchSeen = () => store.set(LAST_SEEN, String(Date.now()));
addEventListener("visibilitychange", () => { if (document.hidden) touchSeen(); });
addEventListener("pagehide", touchSeen);
function landing(prev) {
  if (location.hash || !hasView("waiting")) return;
  if (!prev || Date.now() - prev > 2 * 3600 * 1000) MB.openView("waiting");
}

addEventListener("DOMContentLoaded", () => {
  MB.on("settings", () => loadZone().then((changed) => { if (changed) MB.rerenderView(); })); // a new time zone in Settings redraws the open page in it
  const prev = +store.get(LAST_SEEN) || 0;
  touchSeen();
  if (!sysReduced()) pulse("boot", 1800); // the first screen builds itself once: the quilt, then pills, cells and cards
  // A click made while the page is starting wins over the address it was opened with.
  let movedEarly = false;
  addEventListener("click", () => { movedEarly = true; }, { capture: true, once: true });
  const fromAddress = (fn) => () => (movedEarly ? undefined : fn());
  Promise.all([connect(), loadZone()]).then(() => load()).then(() => { booted = true; }).then(fromAddress(openFromLink)).then(fromAddress(() => MB._fromHash())).then(() => landing(prev)).then(liveReady).catch((err) => { liveReady(); $("messages").innerHTML = `<div class="timestamp">Can't reach the server: ${esc(err.message)}</div>`; });
});

// Private login form: the password goes to the server once and straight into the vault.
async function submitLoginForm(card, cancel) {
  const user = card.querySelector(".lf-user"), pass = card.querySelector(".lf-pass");
  const body = cancel ? { cancel: true } : { username: user.value.trim(), password: pass.value };
  if (!cancel && (!body.username || !body.password)) { card.querySelector(".lf-error").textContent = "Fill in both fields."; return; }
  card.querySelectorAll("button").forEach((b) => (b.disabled = true));
  try {
    await api("POST", `/api/bots/${activeId}/login-form/${card.dataset.id}`, body);
    pass.value = "";
  } catch (err) {
    card.querySelector(".lf-error").textContent = err.message || "Couldn't save.";
    card.querySelectorAll("button").forEach((b) => (b.disabled = false));
  }
}

// ---------------------------------------------------------------------------
// MB: feature registry (MegaBots Phase A). Feature scripts in web/features/ plug in here,
// so they never need to edit this file. See megabots-master-spec.md, section 2.1.
// ---------------------------------------------------------------------------
// A search box above a long pick list (Sprint and Group chat windows): with many Bots the list scrolls inside its own box and the box filters by name. Shown from 8 Bots on.
function pickSearch(listEl, itemSel) {
  const items = [...listEl.querySelectorAll(itemSel)];
  if (items.length < 8) return;
  const box = document.createElement("input");
  box.type = "search"; box.className = "pick-search"; box.placeholder = "Search Bots"; box.setAttribute("aria-label", "Search Bots"); box.autocomplete = "off";
  box.addEventListener("keydown", (e) => { if (e.key === "Enter") e.preventDefault(); });
  box.addEventListener("input", () => { const q = box.value.trim().toLowerCase(); for (const it of items) it.hidden = !!q && !it.textContent.toLowerCase().includes(q); });
  listEl.before(box);
}
const stockRole = (r) => (window.MBI18N ? MBI18N.tr(r) : r); // the starter Bots' role in the chosen language (exact stock text only)
// A Bot's cost in two parts, as icons (a chip for what its AI cost: inference, a microphone for live voice). The words are the hover name and the
// screen-reader name, never on screen, so nothing grows when space is tight. With o.meters each part also gets a small bar, as its share of the Bot's total.
const CS_CHIP = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="6.5" y="6.5" width="11" height="11" rx="2.5"/><path d="M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3"/></svg>';
const CS_MIC = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/></svg>';
function costSplit(inf, voice, o = {}) {
  inf = Math.max(0, +inf || 0); voice = Math.max(0, +voice || 0);
  const note = o.infNote ? MB.t(o.infNote) : "";
  const tot = inf + voice;
  const part = (kind, v, icon, name) => `<span class="cs-i ${kind}" tabindex="0" role="img" title="${esc(name)}" aria-label="${esc(name)} ${money(v) || "$0.00"}" data-tip="${esc(name)}">${icon}${o.meters ? `<i class="cs-m" aria-hidden="true"><i style="width:${tot > 0 && v > 0 ? Math.max(6, Math.round((v / tot) * 100)) : 0}%"></i></i>` : ""}<b>${kind === "inf" && note ? (v > 0 ? `${money(v)} ${esc(note)}` : esc(note)) : money(v) || "$0.00"}</b></span>`;
  return `<span class="cs${o.meters ? " meters" : ""}">${part("inf", inf, CS_CHIP, MB.t("Inference"))}${part("voice", voice, CS_MIC, MB.t("Live voice"))}</span>`;
}
// On a phone there is no hover: a tap on one of the two icons says its name.
document.addEventListener("click", (e) => { const i = e.target.closest?.(".cs-i"); if (i && i.dataset.tip && matchMedia("(hover: none)").matches) MB.toast(i.dataset.tip); });

const MB = {
  // "en" or "es": the language of this device (see i18n.js). i18n.t(text) writes code-built text in it.
  get lang() { return window.MBI18N ? MBI18N.lang : "en"; },
  costSplit,
  t: (en, ...v) => (window.MBI18N ? MBI18N.t(en, ...v) : en),
  // A Bot's or a person's own words (a title, a message, a name, a role, a goal, a note) written into the page: kept as written, never translated.
  serverTitle: (t, approval) => serverTitle(t, approval),
  serverText: (t) => serverText(t), // null in English and for any text that is not the server's own fixed text
  u: (x) => `<span translate="no">${esc(x ?? "")}</span>`,
  syncRail: () => syncRail(),
  closeAbout: () => { if (details.open) closeDetails(); },
  chatMessages: (id) => messages[id] || [], // the messages loaded for a Bot's chat (read only)
  pickSearch,
  product: "", // the product's name: read from /api/state on the first load, never spelled in the web files
  state: { view: null },
  // How an approval's rule line reads to the owner: "Built-in: needs your OK" shows as "Needs your OK".
  // (The server's text is not changed: Activity and the tests use it.)
  ruleLabel(s) { const t = String(s || "").replace(/^Built-in:\s*/i, ""); return t.charAt(0).toUpperCase() + t.slice(1); },
  _views: [], _tabs: [], _cards: [], _extrasFns: [], _details: [], _listeners: {}, _commands: [], _badges: [], _ranks: [], _attach: null,
  _settingsTab: null, _newBot: [], _needs: [], _sideParts: [],
  // A section the left column gets from a module: fn() fills its own element. Runs now and after every redraw of the column.
  sidebarPart(fn) { this._sideParts.push(fn); try { fn(); } catch (err) { console.error(err); } },
  // What an open Today item needs, as one plain line ("Waiting for your OK", "Needs your action: ...").
  needLine: (it) => needLine(it),
  // Plain words for a finished task, shared by the chat, Today and the Work done page.
  work: { money, duration, costWord, title: taskTitle, plainTitle, tzMinutes },
  // A tool's name in plain words ("Used Calendar: respond to event"); see toolWords.
  toolWords: (name) => toolWords(name),
  calmTitle: (t) => calmTitle(t),
  // The owner's clock (see zoneFmt): fmt(options, ms) writes ms in the owner's time zone, clock(ms) is "2:05 PM", daysAgo(ms) counts the
  // owner's days (0 today, 1 yesterday, -1 tomorrow), day(ms) is "2026-11-17".
  zone: { fmt: zoneFmt, clock: clockTime, daysAgo, dayNo: zoneDayNo, day: (ms) => { const p = zoneParts(ms); return `${p.year}-${String(p.month).padStart(2, "0")}-${String(p.day).padStart(2, "0")}`; }, load: loadZone },
  // Runs after the New Bot form creates a Bot: fn(bot, formEl). Add your own fields to
  // #nb-form's .modal-body at load time and save them here.
  newBotCreated(fn) { this._newBot.push(fn); },

  // Pages in the sidebar. render(el) fills the page body; badge() returns a number or "".
  // Options: { id, title, icon (svg), order, badge(), render(el), actions(el)?, nav: true,
  //   group: "main" | "tools" (default by id), layout: "full" (no padding, whole sheet),
  //   subtitle() (a short line after the title, e.g. a count),
  //   nav: false (the page stays registered and opens by #view=<id>, the box and links, but has no item in the
  //   left column or the phone bar) }
  view(v) { this._views.push({ order: 50, nav: true, ...v }); this._views.sort((a, b) => a.order - b.order); renderNav(); if (this.state.view === v.id) renderView(); },
  // A section of Settings: { id, title, lead (one line under the title), order, render(el),
  //   page (which page it sits on: "you", "ai", "spend", "may", "accounts", "notify", "computer"; without it the
  //   section gets a page of its own at the end of the list),
  //   heading (a title shown above the section on its page), words (extra words the box can find it by),
  //   summary() (the sentence on the overview: a string, { text, needs: true } for amber, or a promise of either) }
  settingsTab(t) { this._tabs.push({ order: 50, ...t }); this._tabs.sort((a, b) => a.order - b.order); },
  // A custom chat card: match(m) picks messages (by m.question), render(m) returns its HTML,
  // onClick(e, m, cardEl) handles clicks inside it.
  card(c) { this._cards.push({ id: c.id || `card${this._cards.length}`, ...c }); },
  // Extra HTML under a message: fn(m) returns HTML or "".
  messageExtra(fn) { this._extrasFns.push(fn); },
  // A section in the Bot's About sheet: { id, order, render(el, bot) }. Sections stack in `order`; `tab` is ignored.
  detailsSection(d) { this._details.push({ order: 50, ...d }); this._details.sort((a, b) => a.order - b.order); },
  // Live server events by type (e.g. "activity", "waiting", "settings"). fn(event)
  on(type, fn) { (this._listeners[type] ||= []).push(fn); },
  // The paperclip in the composer: fn(botId)
  composerAttach(fn) { this._attach = fn; },
  // Commands for the Cmd-K palette: { id, title, run() }
  command(c) { this._commands.push(c); },
  // How many things wait on you from this Bot: fn(bot) returns a number. Any above 0 makes it "needs".
  needs(fn) { this._needs.push(fn); },
  // One state for a Bot, used everywhere it appears: "mine" (you drive its computer),
  // "needs" (something waits on you), "working" or "idle".
  botState(b) {
    if (b.control) return "mine";
    if (this._needs.reduce((n, fn) => { try { return n + (+fn(b) || 0); } catch { return n; } }, 0) > 0) return "needs";
    if (b.job?.status === "needs_you") return "needs"; // one state: the dot, the header and the list all read this
    return b.working ? "working" : "idle";
  },
  // A Bot's face (span.fw) at tile size T: its state class, data-bot, data-temper, --c and --tempo, and the amber dot when
  // something waits on you. opts: { still (no motion; by default under 32 px), state, dot: false, identity: true (resting face, still) }.
  avatarP(b, T = 28, opts = {}) {
    const o = typeof opts === "object" && opts ? opts : {};
    // identity: the face only says "which Bot" (member chips, Costs rows, pickers, Settings, Library): the resting face, no motion.
    // Without it the face shows the Bot's live mood, which only the wall cell, the chat header, Today cards and rows about
    // current work (job rows, the job page head) should do.
    if (o.identity === true) return faceHtml(b, T, "idle", { still: true, dot: false, big: o.big === true });
    return faceHtml(b, T, o.state || faceState(b), { still: o.still ?? T < 32, dot: o.dot, big: o.big === true });
  },
  // You answered a Bot's card: its face lights up, its cell flashes once, and after the last card every Bot hops once.
  // `last` says it was the only card left (Today knows; in a chat it is read from the waiting list).
  answered(botId, last) {
    if (!bot(botId)) return;
    if (last == null) { try { last = (MB.waiting?.data?.().counts?.open ?? 2) <= 1; } catch { last = false; } }
    moment(botId, "eureka", 1500);
    if (reduced()) return;
    just[botId] = true; renderSidebar();
    setTimeout(() => { delete just[botId]; renderSidebar(); }, 900);
    if (last) setTimeout(() => pulse("wave", 1700), 500);
  },
  pulse(name, ms) { pulse(name, ms); },
  reduced: () => reduced(),
  moment: (id, state, ms) => moment(id, state, ms),
  endMoment: (id, state) => endMoment(id, state),
  poster: (b, size) => poster(b, size),
  pokeVars: (b) => pokeVars(b),
  temperOf: (b) => temperOf(b),
  doneLine: (id) => doneLine[id] || null,
  // The mood of a Bot's face from what the web knows (see moodOf). Thin adapter over Faces.moodOf.
  moodOf: (b) => moodOf(b),
  // The mood of one job on its own (a job row, the job page head): { status, stopReason, planning, progressAt, finishedAt } in, a face state out.
  jobMood: (j) => jobMood(j),
  // The small "working" mark for a Bot that needs you and is still busy ("" otherwise).
  workMark: (b) => workMark(b),
  plain,
  // The box (Ctrl/Cmd K): ask for anything, or search. Optional starting text. Set by the polish feature.
  openPalette(prefill) { this._openPalette?.(typeof prefill === "string" ? prefill : ""); },
  // A Bot's role line ("Chief of staff"), once loaded.
  role: (id) => (roles[id] ? stockRole(roles[id]) : ""),
  // A small badge on a Bot's sidebar row: fn(bot) returns HTML or "".
  botBadge(fn) { this._badges.push(fn); },
  // Sort weight for Bots in the sidebar (higher floats up): fn(bot) returns a number.
  botRank(fn) { this._ranks.push(fn); },

  applyReactions: (...a) => { applyReactions(...a); render(true); },
  api: (...a) => api(...a), esc: (x) => esc(x), md: (x) => md(x), mdBot: (x) => mdBot(x), plainSrc: (x, n) => plainSrc(x, n), linkify: (x) => linkify(x), avatar: (...a) => avatar(...a), faceHtml: (...a) => faceHtml(...a), when: (t) => when(t),
  bot: (id) => bot(id), bots: () => bots, me: () => me, meFace: (T) => meFace(T), setMe(m) { me = { ...me, ...m }; renderSidebar(); try { renderChat(true); } catch { /* no chat open */ } }, activeBot: () => activeId,
  openBot(id) { return open(id); },
  // Opens a Bot's chat and sends it the owner's words, as if typed in its box ("Build my team").
  async sendTo(id, text) { await open(id); await sendText(text); },
  closeApps() { closeApps(); },
  // Opens a Bot's chat with words waiting in its box, not sent. If the box has words, these go on a new line after them.
  async draftTo(id, text) { await open(id); const box = $("input"), had = box.value.trim() ? box.value.replace(/\s+$/, "") : ""; if (!box.value.includes(text)) box.value = had ? `${had}\n${text}` : text; box.focus(); autosize(); }, // never wipes what the owner already typed
  openNewBot() { openNewBot(); },
  deleteBot: (id) => deleteBot(id),
  editBot: (id) => editBot(id),
  renderSidebar: () => renderSidebar(),
  openView(id) {
    // Same page again (for example after Back on a phone): no hashchange fires, so show it here.
    if (location.hash === `#view=${id}`) { document.querySelector(".app").classList.add("mobile-main"); return; }
    location.hash = `view=${id}`;
  },
  // Apps: the settings sections registered with page "accounts", shown in a window (a full screen on a phone).
  appsTabs() { return this._tabs.filter(inApps); },
  openApps(tab) { openApps(tab); },
  aiReturnName: () => aiReturnName(),
  aiBack: (id) => aiBack(id),
  openSettings(tab) {
    // The old ids still work: spending opens Costs with the limit controls, accounts open Apps.
    if (tab) {
      const t = this._tabs.find((x) => x.id === tab), page = (t && t.page) || OLD_TAB_PAGE[tab] || tab;
      if (page === "spend") { this._costsLimit = true; return void this.openView("activity"); }
      if (page === "accounts" && (this.appsTabs().length || t)) return void openApps(t ? t.id : null);
    }
    this._settingsTab = tab || null;
    const already = this.state.view === "settings";
    this.openView("settings");
    if (already) this.rerenderView(); // same page: no hashchange, so redraw for the new tab
  },
  // Bot settings for the Settings pages: the installed harnesses, a harness's model list, and saving a Bot's change.
  icon: (n) => IC[n] || SI[n] || "",
  // The cost line for work a Bot does, from the AI it runs on: plan, key or its own. "" when the AI is not known.
  aiCost(botId) {
    const b = bot(botId), p = b && providers.length ? provById(b.provider) : null;
    return p ? { plan: t("costPlan"), key: t("costKey"), own: t("costOwn") }[aiKind(p)] : "";
  },
  harnesses: () => (harnesses.length ? harnesses : Object.keys(HARNESS_NAMES)),
  harnessName: (h) => HARNESS_NAMES[h] || h,
  // AI providers (A2): the list from the server, one by id, and the key a Bot's models load by.
  providers: () => providers,
  provider: (id) => provById(id),
  modelKey: (b) => provKey(b),
  providerOptions: (current) => providerOptions(current),
  models: (h) => loadModels(h),
  isModel: (m, b) => isModel(m, b),
  async saveBot(id, patch) { const b = await api("PATCH", `/api/bots/${id}`, patch); upsertBot(b); render(true); return b; },
  refresh() { render(true); },
  rerenderView() { renderView(); },
  // Redraw the open chat, keeping its scroll (cards.js, when a card's job becomes known after the chat drew it).
  rerenderChat() { if (activeId && !this.state.view) renderChat(true); },
  // Draws every message of a Bot's chat (a card or link points at an older one).
  showAllMessages(id) { chatStart[id] = 0; chatHold[id] = true; if (id === activeId && !this.state.view) renderChat(true); },
  // MB.toast(text, ms) or MB.toast(text, { kind: "error", ms }). Shows under the top bar.
  toast(text, opts = {}) {
    const o = typeof opts === "number" ? { ms: opts } : opts || {};
    const err = o.kind === "error";
    const t = $("toast");
    t.className = `toast ${err ? "error" : ""}`;
    t.setAttribute("role", err ? "alert" : "status");
    t.innerHTML = `${err ? IC.alert : IC.check}<span>${esc(err ? plain(text) : text)}</span>`; // only an error toast carries a server sentence; a Bot's own words keep "room" and "piece"
    t.hidden = false;
    void t.offsetWidth; // restart the entrance animation
    t.classList.add("show");
    clearTimeout(this._toastTimer); this._toastTimer = setTimeout(() => (t.hidden = true), o.ms || (err ? 5500 : 3500));
  },
  // Keeps a list in sync with the server: GET path now and on each event of `type`.
  narrow: () => innerWidth <= 760,

  _emit(e) { for (const fn of this._listeners[e.type] || []) try { fn(e); } catch (err) { console.error(err); } },
  _extras(m) { return this._extrasFns.map((fn) => { try { return fn(m) || ""; } catch (err) { console.error(err); return ""; } }).join(""); },
  _botBadges(b) { return this._badges.map((fn) => { try { return fn(b) || ""; } catch { return ""; } }).join(""); },
  _botRank(b) { return this._ranks.reduce((n, fn) => { try { return n + (+fn(b) || 0); } catch { return n; } }, 0); },
  _fromHash() {
    // A page is "#view=<id>"; a job is "#job/<id>" (its page is the view "job").
    const id = location.hash.match(/^#view=([\w-]+)/)?.[1] || (location.hash.startsWith("#job/") ? "job" : null);
    if (id === MB.state.view) { if (id) document.querySelector(".app").classList.add("mobile-main"); return; }
    MB.state.view = id && MB._allViews().some((v) => v.id === id) ? id : null;
    if (MB.state.view !== "settings") aiReturn = null; // leaving Settings forgets where the add-a-key trip was to return
    if (MB.state.view) { if (details.open) closeDetails(); document.querySelector(".app").classList.add("mobile-main"); }
    render(true);
  },
  _allViews() { return [...this._views, SETTINGS_VIEW, MORE_VIEW]; },
};
window.MB = MB;

// Settings: an overview (one row per page, each saying how things are set now) and the pages.
// A section (MB.settingsTab) says which page it sits on. One without a page gets a page of its own at the end.
// MB._settingsTab picks what shows: a section id, a page id, or nothing for the overview.
const SI = {
  grid: I('<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>'),
  user: I('<circle cx="12" cy="8" r="3.5"/><path d="M5 20c.8-3.6 3.6-5.5 7-5.5s6.2 1.9 7 5.5"/>'),
  spark: I('<path d="M11 4l1.9 5.1L18 11l-5.1 1.9L11 18l-1.9-5.1L4 11l5.1-1.9z"/><path d="M18.5 16v4M16.5 18h4"/>'),
  coin: I('<circle cx="12" cy="12" r="8"/><path d="M14.6 9.6c-.5-.9-1.4-1.4-2.6-1.4-1.5 0-2.6.8-2.6 1.9 0 2.6 5.4 1.2 5.4 3.9 0 1.1-1.2 1.9-2.8 1.9-1.2 0-2.2-.5-2.7-1.4M12 6.7v1.5M12 15.9v1.4"/>'),
  plug: I('<path d="M9 3.5v4M15 3.5v4M6.5 7.5h11V11a5.5 5.5 0 0 1-11 0zM12 16.5v4"/>'),
  bell: I('<path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2.2 2.2 0 0 0 4 0"/>'),
  lock: I('<rect x="5.5" y="10.5" width="13" height="9" rx="2"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5"/>'),
  keys: I('<rect x="3" y="6.5" width="18" height="11" rx="2"/><path d="M7 10.5h.01M11 10.5h.01M15 10.5h.01M8 14h8"/>'),
  plus: I('<path d="M12 5v14M5 12h14"/>'),
  mic: I('<rect x="9" y="3.5" width="6" height="10.5" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v2.5"/>'),
  people: I('<circle cx="9" cy="8.5" r="3"/><path d="M3.5 19c.6-3 2.7-4.7 5.5-4.7s4.9 1.7 5.5 4.7M16 5.8a3 3 0 0 1 0 5.4M17.5 14.6c1.7.5 2.8 2 3.2 4.4"/>'),
  image: I('<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M5 17l4.5-4.5 3 3 2.5-2.5L19 16"/>'),
  branch: I('<circle cx="7" cy="6" r="2"/><circle cx="7" cy="18" r="2"/><circle cx="17" cy="9" r="2"/><path d="M7 8v8M17 11c0 3-4 3-8 5"/>'),
  down: I('<path d="M12 4.5v10M7.5 10.5L12 15l4.5-4.5M5 19.5h14"/>'),
  repeat: I('<path d="M5 11V9a2 2 0 0 1 2-2h11l-2.5-2.5M19 13v2a2 2 0 0 1-2 2H6l2.5 2.5"/>'),
  page: I('<path d="M7 3.5h7l4 4V20a.5.5 0 0 1-.5.5h-10A.5.5 0 0 1 7 20z"/>'),
  clock: I('<circle cx="12" cy="12" r="8"/><path d="M12 7.5V12l3 2"/>'),
  archive: I('<rect x="3.5" y="4.5" width="17" height="4" rx="1"/><path d="M5 8.5V19h14V8.5M10 12.5h4"/>'),
};
const SET_PAGES = [
  { id: "you", title: "You", icon: SI.user, lead: "" },
  { id: "plan", title: "Plan", icon: SI.coin, lead: "" }, // license.js sets the words (English or Spanish)
  { id: "ai", title: "AI accounts", icon: SI.spark, lead: "" },
  { id: "may", title: "What Bots may do", icon: IC.check, lead: "" },
  { id: "notify", title: "Notifications", icon: SI.bell, lead: "" },
  { id: "computer", title: "Computer", icon: IC.monitor, lead: "" },
  { id: "activity", title: "Activity", icon: SI.clock, lead: "" },
  { id: "archived", title: "Archived", icon: SI.archive, lead: "" },
];
// The pages that have at least one section, each with its sections in order.
// Spending lives on the Costs page and connected accounts in Apps, so Settings has five pages.
const inCosts = (t) => t.page === "spend";
const inApps = (t) => t.page === "accounts";
function settingsPages() {
  const pages = SET_PAGES.map((p) => ({ ...p, tabs: [] }));
  for (const t of MB._tabs) {
    if (inCosts(t) || inApps(t) || (!MB.saas && ["seats", "seatteam", "plan"].includes(t.id))) continue;
    const id = t.page || `tab-${t.id}`;
    let p = pages.find((x) => x.id === id);
    if (!p) pages.push(p = { id, title: t.title, icon: ({ voice: SI.mic, vault: SI.lock, "tab-seatteam": SI.people, "tab-seats": SI.people, "tab-media": SI.image, "tab-github": SI.branch, "tab-export": SI.down, "tab-routines": SI.repeat, "tab-spaces": SI.grid, "tab-ai-bots": SI.spark, "tab-usage": SI.coin, "tab-freezes": SI.clock, "tab-general": SI.user, "tab-text-size": SI.user })[id] || SI.page, lead: t.lead || "", tabs: [] });
    p.tabs.push(t);
  }
  return pages.filter((p) => p.tabs.length);
}
MB.lastMessage = lastMessageOf;
MB.settingsPages = settingsPages;

// Old section ids that still open the right page when no section of that id is registered.
const OLD_TAB_PAGE = { general: "you", "house-rules": "you", rules: "may", "approval-rules": "may", usage: "spend", logins: "vault", accounts: "accounts", notifications: "notify", computer: "computer" };

// Hints. MB.hints(root) finds every .s-hint under root and gives it a round "?" button at the end of its label
// (the row title, card head or section title just before it). The hint stays hidden until that button is pressed,
// then shows in place; press again to hide. Safe to call again: a hint is only handled once. It watches root, so
// a module that redraws its rows keeps the buttons.
const LABEL = ".s-t, .mb-card-head, .mb-section-title, h2, h3, label";
let hintN = 0;
function addHints(root) {
  for (const h of root.querySelectorAll(".s-hint:not([data-hint])")) {
    h.dataset.hint = "1";
    if (!h.id) h.id = `hint-${++hintN}`;
    let label = null;
    for (let p = h.previousElementSibling; p && !label; p = p.previousElementSibling) if (p.matches(LABEL)) label = p;
    for (let c = h.parentElement?.closest(".mb-row, .d-card, .st-sec"); c && !label; c = c.parentElement?.closest(".mb-row, .d-card, .st-sec")) {
      label = [...c.querySelectorAll(LABEL)].filter((l) => !l.contains(h) && (l.compareDocumentPosition(h) & Node.DOCUMENT_POSITION_FOLLOWING)).pop() || null;
    }
    const name = (label?.textContent || "").replace(/\?$/, "").trim();
    const b = document.createElement("button");
    b.type = "button"; b.className = "s-q"; b.textContent = "?";
    b.setAttribute("aria-expanded", "false"); b.setAttribute("aria-controls", h.id);
    b.setAttribute("aria-label", name ? `Explain: ${name}` : "Explain"); b.title = "Explain";
    if (label) label.appendChild(b); else h.before(b);
  }
}
MB.hints = (root) => {
  if (!root) return;
  addHints(root);
  if (root._hintObs) return;
  let queued = false;
  root._hintObs = new MutationObserver(() => { if (queued) return; queued = true; requestAnimationFrame(() => { queued = false; if (root.isConnected) addHints(root); }); });
  root._hintObs.observe(root, { childList: true, subtree: true });
};
document.addEventListener("click", (e) => {
  const q = e.target.closest(".s-q");
  if (!q) return;
  const h = document.getElementById(q.getAttribute("aria-controls"));
  if (!h) return;
  const on = !h.classList.contains("open");
  h.classList.toggle("open", on);
  q.setAttribute("aria-expanded", String(on));
});

// Each draw of Settings has a number. An answer that arrives for an older draw is dropped.
let settingsGen = 0;
function fillSummaries(el, pages, gen) {
  for (const p of pages) for (const t of p.tabs) {
    if (!t.summary) continue;
    Promise.resolve().then(() => t.summary()).then((r) => {
      if (gen !== settingsGen || !el.isConnected || !r) return;
      const text = typeof r === "string" ? r : r.text, needs = typeof r === "object" && !!r.needs;
      el.querySelectorAll(`[data-sum="${t.id}"]`).forEach((n) => { n.textContent = text || ""; n.closest(".orow")?.classList.toggle("needs", needs); });
      if (needs) el.querySelector(`.snav [data-page="${p.id}"] .dot`)?.removeAttribute("hidden");
    }).catch(() => { /* the row keeps its plain line */ });
  }
}

const SETTINGS_VIEW = {
  id: "settings", title: "Settings", nav: false,
  render(el) {
    const gen = ++settingsGen, pages = settingsPages();
    if (!pages.length) { el.innerHTML = `<div class="mb-empty">No settings yet.</div>`; return; }
    const sel = MB._settingsTab;
    const rawTab = sel && MB._tabs.find((t) => t.id === sel);
    const tab = rawTab && (MB.saas || !["seats", "seatteam", "plan"].includes(rawTab.id)) ? rawTab : null;
    // On a laptop Settings opens straight to a page, with the list at the side. On a phone the overview is the list.
    const cur = !sel || sel === "overview" ? (MB.narrow() ? null : pages[0]) : tab ? pages.find((p) => p.tabs.includes(tab)) : pages.find((p) => p.id === sel || p.id === OLD_TAB_PAGE[sel]) || null;
    MB._settingsTab = cur ? (tab || cur.tabs[0]).id : null;
    const focus = cur && (tab && cur.tabs.includes(tab) ? tab : cur.tabs[0]);
    const phone = MB.narrow();
    // The list on the left (desktop only; on a phone the overview is the list).
    const nav = phone ? "" : `<nav class="snav" aria-label="Settings pages">${pages.map((p) =>
      `<button type="button" class="${cur === p ? "on" : ""}" ${cur === p ? 'aria-current="page"' : ""} data-page="${p.id}" data-stab="${p.tabs[0].id}">${p.icon}${esc(p.title)}<i class="dot" hidden></i></button>`).join("")}</nav>`;
    let body;
    if (!cur) {
      const row = (p, t, sub) => `<button type="button" class="orow ${sub ? "sub" : ""}" data-page="${p.id}" data-stab="${t.id}">${sub ? "" : `<span class="ico">${p.icon}</span>`}<span class="name">${esc(sub ? t.heading || t.title : p.title)}</span><span class="now" data-sum="${t.id}">${t.summary ? "" : esc(sub ? "" : p.lead)}</span>${IC.right}</button>`;
      body = `<div class="s-top"><h2 class="s-title" tabindex="-1">Settings</h2></div>
        <div class="d-card scard">${pages.map((p) => row(p, p.tabs[0], false) + p.tabs.slice(1).map((t) => row(p, t, true)).join("")).join("")}</div>`;
    } else {
      body = `<div class="s-top"><h2 class="s-title ${focus === cur.tabs[0] ? "on" : ""}" tabindex="-1" data-stab="${cur.tabs[0].id}">${esc(cur.title)}</h2></div>
        <div class="mb-tab-body" id="mb-tab-body">${cur.tabs.map((t, i) => `<section class="st-sec" data-tab="${t.id}" id="stab-${t.id}">${
          i > 0 ? `<h3 class="mb-section-title st-head ${focus === t ? "on" : ""}" data-stab="${t.id}">${esc(t.heading || t.title)}</h3>`
            : t.heading ? `<h3 class="mb-section-title st-head">${esc(t.heading)}</h3>` : ""}<div class="st-sec-body"></div></section>`).join("")}</div>`;
    }
    el.innerHTML = `<div class="settings ${cur ? "is-page" : "is-overview"}">${nav}<div class="sbody enter">${body}</div></div>`;
    $("view-body").scrollTop = 0;
    // When the list is a row of tabs (a narrow page), keep the chosen tab in sight after the redraw.
    { const on = el.querySelector(".snav button.on"), nav = on?.parentElement; if (on && nav.scrollWidth > nav.clientWidth) nav.scrollLeft = Math.max(0, on.offsetLeft - (nav.clientWidth - on.offsetWidth) / 2); }
    // After a click or Enter on a row or list item, keep keyboard focus: the list button used, or the page title on a phone.
    if (MB._settingsFocus) {
      MB._settingsFocus = false;
      (el.querySelector(`.snav [aria-current="page"]`) || el.querySelector(".s-title"))?.focus({ preventScroll: true });
    }
    if (cur) for (const t of cur.tabs) {
      const host = el.querySelector(`#stab-${t.id} .st-sec-body`);
      try { t.render(host); } catch (err) { console.error(err); host.textContent = "This part failed to load."; }
    }
    MB.hints(el);
    if (cur && focus !== cur.tabs[0]) el.querySelector(`#stab-${focus.id}`)?.scrollIntoView({ block: "start" });
    fillSummaries(el, pages, settingsGen);
  },
};
// Crossing the phone width changes the layout (list or no list), so draw the page again.
// It waits while a field on the page has focus or holds text that is not saved yet (marked data-dirty).
matchMedia("(max-width: 760px)").addEventListener("change", () => {
  if (MB.state.view !== "settings") return;
  const a = document.activeElement;
  if (a?.closest?.(".sbody") && a.matches("input, textarea, select")) return;
  if ($("view-body").querySelector(".sbody [data-dirty=\"1\"]")) return;
  MB.rerenderView();
});

// ---- More: the phone's fifth tab. Four big tiles, one for each place that is not on the bar. The laptop has the same places in its side menu. ----
let moreFrom = false; // a page opened from More goes back to More
const MORE_VIEW = {
  id: "more", title: "More", nav: false, hideInBox: true, order: 90,
  render(el) {
    const rows = [];
    if (hasView("activity")) rows.push(["activity", "Costs", IC.coin]);
    if (MB.appsTabs().length) rows.push(["apps", "Apps", IC.apps]);
    if (hasView("memory")) rows.push(["memory", "Memory", MB._allViews().find((v) => v.id === "memory")?.icon || ""]);
    rows.push(["vault", "Vault", IC.vault]);
    rows.push(["settings", "Settings", IC.gear]);
    // A plain page: four rows, each with an arrow. No tiles, no sublines (detail is on the page that opens).
    el.innerHTML = `<div class="more-page more-rows" role="list"><span class="more-spend" data-spend-slot></span>${rows.map(([id, t, ic]) => `<button type="button" role="listitem" class="more-row" data-more="${id}"><span class="mr-ico">${ic}</span><span class="mr-t">${t}</span>${IC.right}</button>`).join("")}</div>`;
    const slot = el.querySelector("[data-spend-slot]");
    if (slot && MB.spendMount) { const b = document.createElement("button"); b.type = "button"; slot.replaceWith(b); MB.spendMount(b, true); }
    el.querySelector(".more-rows").addEventListener("click", (e) => {
      const k = e.target.closest("[data-more]")?.dataset.more;
      if (!k) return;
      moreFrom = true;
      if (k === "activity") MB.openView(k);
      else if (k === "apps") openApps();
      else if (k === "memory") MB.openView("memory");
      else if (k === "vault") MB.openVault();
      else MB.openSettings();
    });
  },
};

const NAV_MAIN = ["waiting", "library", "make", "activity", "memory"];
const navGroup = (v) => v.group || (NAV_MAIN.includes(v.id) ? "main" : "tools");
const navIcon = (v) => `<span class="mb-nav-icon">${NAV_ICONS[v.id] || v.icon || ""}</span>`;
const hasView = (id) => MB._views.some((v) => v.id === id);

// The phone's bottom bar: Today, Bots, Library, Boards, More. More opens big tiles for Costs, Apps, Vault and Settings. Search sits in the top bar.
// One colour for each place: the same on the phone's bar and the laptop's tiles.
const PLACE_COLORS = { waiting: "#f2a93b", bots: "#4f8cff", library: "#3fbf6f", make: "#ec4899", more: "#4fb5a5", activity: "#3fbf6f", apps: "#4f8cff", vault: "#f2a93b", settings: "#0ea5e9" };
const placeColor = (id) => PLACE_COLORS[id] || "#8a8f99";
function phoneTabs() {
  const t = [];
  if (hasView("waiting")) t.push({ id: "waiting", title: "Today", icon: IC.home });
  t.push({ id: "bots", title: "Bots", icon: IC.bots });
  if (hasView("library")) t.push({ id: "library", title: "Library", icon: IC.folder });
  if (hasView("make")) t.push({ id: "make", title: "Boards", icon: IC.boards });
  t.push({ id: "more", title: "More", icon: IC.more });
  return t;
}
// Which tab is showing: "" inside a chat or a page opened from More (those have a back arrow instead).
function currentTab() {
  const app = document.querySelector(".app");
  if (!app.classList.contains("mobile-main")) return "bots";
  const id = MB.state.view;
  if (moreFrom && (id === "activity" || id === "settings" || id === "memory" || id === "notes")) return "more"; // Costs, Settings and Memory opened from More: the More tab stays lit
  if (id === "spaces") return "library"; // Spaces open from the Library's tabs
  return id && phoneTabs().some((t) => t.id === id) ? id : "";
}
function syncTab() {
  const app = document.querySelector(".app"), cur = currentTab();
  setAttr(app, "data-tab", cur);
  document.querySelectorAll("#tabbar [data-tab]").forEach((b) => {
    b.classList.toggle("on", b.dataset.tab === cur);
    setAttr(b, "aria-current", b.dataset.tab === cur ? "page" : "false");
  });
}
new MutationObserver(syncTab).observe(document.querySelector(".app"), { attributes: true, attributeFilter: ["class"] });

function badgeOf(v) {
  let badge = "";
  try { badge = v.badge ? v.badge() : ""; } catch {}
  return badge ? `<span class="mb-nav-badge ${v.id === "waiting" ? "signal" : ""}">${esc(badge)}</span>` : "";
}

function renderNav() {
  const nav = $("mb-nav");
  if (!nav) return;
  const placeItem = (id, title, icon, hidden) => `<button class="foot-tile ${MB.state.view === id ? "active" : ""}" id="${id}-btn" data-place="${id}" title="${title}" aria-label="${title}" style="--pc:${placeColor(id)}" ${hidden ? "hidden" : ""}>
    <span class="ft-ico">${icon}</span><span class="ft-lab">${title}</span></button>`;
  const item = (v) => `<button class="mb-nav-item ${MB.state.view === v.id || (v.id === "library" && MB.state.view === "spaces") ? "active" : ""}" data-view="${v.id}" title="${esc(v.title)}" style="--pc:${placeColor(v.id)}">
    ${navIcon(v)}<span class="mb-nav-title">${esc(v.title)}</span>${badgeOf(v)}</button>`;
  // Two page items: Today and Library. Pages with nav: false are reached from the box, Today and links.
  // The tools group is gone from the column (#nav-tools stays in the page, empty).
  // Today, Library, Costs (the order of the phone's tabs), whatever order the pages registered in.
  const slot = (v) => { const i = NAV_MAIN.indexOf(v.id); return i < 0 ? NAV_MAIN.length : i; };
  const mains = MB._views.filter((v) => v.nav && navGroup(v) === "main").sort((a, b) => slot(a) - slot(b));
  // On a wide laptop Costs and Memory sit behind one "More" row (as on the phone) so the Bots, Group chats, Huddles and Sprints below get the room.
  const tuck = (v) => v.id === "activity" || v.id === "memory";
  const extras = mains.filter(tuck);
  const places = mains.map((v) => tuck(v) ? item(v).replace('class="mb-nav-item ', 'class="mb-nav-item nav-extra ') : item(v));
  if (extras.length) places.push(`<button class="mb-nav-item nav-more ${extras.some((v) => MB.state.view === v.id) ? "active" : ""}" id="nav-more" title="More" aria-label="More" aria-haspopup="menu" style="--pc:${placeColor("more")}"><span class="mb-nav-icon">${IC.more}</span><span class="mb-nav-title">More</span></button>`);
  // The same places as the phone's More page, so a laptop and a phone have one way to each place (Costs is a page of its own in the list above).
  setHtml($("nav-main"), places.join(""));
  // Apps, Vault and Settings: three small labelled tiles in the strip beside the owner's name (the same places as the phone's More page).
  const hasApps = MB.appsTabs().length > 0, hasVault = true;
  setHtml($("foot-places"), [placeItem("apps", "Apps", IC.apps, !hasApps), placeItem("vault", "Vault", IC.vault, !hasVault), placeItem("settings", "Settings", IC.gear, false)].join(""));
  setHtml($("nav-tools"), "");
  $("settings-btn")?.classList.toggle("active", MB.state.view === "settings");
  setHtml($("tabbar"), phoneTabs().map((t) => {
    const v = MB._views.find((x) => x.id === t.id);
    return `<button data-tab="${t.id}" aria-label="${t.title}" style="--pc:${placeColor(t.id)}"><span class="pt-ico">${t.icon}</span><span class="pt-lab">${t.title}</span>${v ? badgeOf(v) : ""}</button>`;
  }).join(""));
  syncTab();
}

let renderedView = null;
function renderView() {
  const app = document.querySelector(".app");
  const v = MB.state.view && MB._allViews().find((x) => x.id === MB.state.view);
  $("view").hidden = !v;
  document.querySelector("main.chat").hidden = !!v;
  app.classList.toggle("has-view", !!v);
  if (!v) { renderedView = null; syncTab(); return; }
  let sub = "";
  try { sub = v.subtitle ? v.subtitle() : ""; } catch {}
  $("view-sub").textContent = sub || "";
  // A page can drop its own top bar on desktop (Today); the bar stays in the page, and the phone keeps it.
  $("view").classList.toggle("no-header", v.header === false);
  // Re-render only when the page changes; pages update themselves on live events.
  if (renderedView === v.id) return;
  if (booted && !sysReduced()) pulse("swap", 900); // a new place: the content fades up and its tiles pop in
  renderedView = v.id;
  $("view-title").textContent = v.title;
  $("view-actions").innerHTML = "";
  // Every page gets a fresh body element. A page that finishes loading late (its answer arrives after you moved on)
  // then draws into a body that is no longer on screen, never over the page you are looking at.
  const oldBody = $("view-body");
  const body = document.createElement("section");
  body.id = "view-body";
  oldBody.replaceWith(body);
  body.className = `view-body ${v.layout === "full" ? "full" : ""}`;
  if (v.actions) try { v.actions($("view-actions")); } catch (err) { console.error(err); }
  // On a phone every tab page has the same top bar: the quilt and name on the left, search on the right. Costs, Apps, Vault and Settings live under More.
  if (phoneTabs().some((t) => t.id === v.id)) $("view-actions").insertAdjacentHTML("beforeend", `<button type="button" class="icon-btn phone-only" data-phone-search title="Ask or search" aria-label="Ask or search">${IC.search}</button>`);
  try { v.render(body); } catch (err) { console.error(err); body.textContent = "This page failed to load."; }
  syncTab();
}
// Pages call MB.rerenderView() to redraw themselves.
MB.rerenderView = () => { renderedView = null; renderView(); };

$("mb-nav").addEventListener("click", (e) => {
  const more = e.target.closest("#nav-more");
  if (more) {
    const items = MB._views.filter((v) => v.nav && (v.id === "activity" || v.id === "memory")).map((v) => ({ label: v.title, onClick: () => MB.openView(v.id) }));
    return void MB.menu(more, items, { label: "More places" });
  }
  const b = e.target.closest("[data-view]");
  if (b) return void MB.openView(b.dataset.view);
  const p = e.target.closest("[data-place]")?.dataset.place;
  if (p === "apps") openApps(); else if (p === "settings") MB.openSettings();
});
$("foot-places").addEventListener("click", (e) => {
  const p = e.target.closest("[data-place]")?.dataset.place;
  if (p === "apps") openApps(); else if (p === "vault") MB.openVault(); else if (p === "settings") MB.openSettings();
});

// ---- Apps: the sections registered with page "accounts", in a window over the work (a full screen on a phone) ----
let appsReturn = null;
// Whether the last input was the keyboard: only then does the close button take the focus ring on open.
let appsKeyboard = false;
addEventListener("keydown", () => { appsKeyboard = true; }, true);
addEventListener("pointerdown", () => { appsKeyboard = false; }, true);
function openApps(tabId) {
  const tabs = MB.appsTabs();
  if (!tabs.length) return;
  appsReturn = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : $("apps-btn");
  const body = $("apps-body");
  body.innerHTML = tabs.map((t, i) => `<section class="st-sec" data-tab="${t.id}" id="atab-${t.id}">${tabs.length > 1 || t.heading ? `<h3 class="mb-section-title st-head">${esc(t.heading || t.title)}</h3>` : ""}<div class="st-sec-body"></div></section>`).join("");
  for (const t of tabs) {
    const host = body.querySelector(`#atab-${t.id} .st-sec-body`);
    try { t.render(host); } catch (err) { console.error(err); host.textContent = "This part failed to load."; }
  }
  MB.hints(body);
  $("apps").hidden = false;
  body.scrollTop = 0;
  if (tabId) body.querySelector(`#atab-${tabId}`)?.scrollIntoView({ block: "start" });
  // After a click or tap the window itself takes the focus (no ring); after a key, the close button does.
  (appsKeyboard ? $("apps-close") : document.querySelector("#apps .apps-modal")).focus({ preventScroll: true });
}
function closeApps() {
  if ($("apps").hidden) return;
  $("apps").hidden = true;
  $("apps-body").innerHTML = "";
  const back = appsReturn && appsReturn.isConnected && !appsReturn.hidden ? appsReturn : $("apps-btn");
  appsReturn = null;
  try { back.focus({ preventScroll: true }); } catch { /* gone */ }
}
$("apps-close").addEventListener("click", closeApps);
$("apps-back").addEventListener("click", closeApps);
$("apps").addEventListener("mousedown", (e) => { if (e.target === $("apps")) closeApps(); });
document.addEventListener("keydown", (e) => {
  if ($("apps").hidden) return;
  if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); return void closeApps(); }
  if (e.key !== "Tab") return;
  // Keep Tab inside the window.
  const f = [...$("apps").querySelectorAll('button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])')].filter((x) => !x.disabled && x.offsetParent !== null);
  if (!f.length) return;
  const first = f[0], last = f[f.length - 1];
  if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
}, true);
// A return to "#accounts" (from signing in somewhere) opens Apps.
function accountsHash() {
  if (location.hash !== "#accounts" && location.hash !== "#apps") return;
  history.replaceState(null, "", location.pathname + location.search);
  MB.openApps();
}
addEventListener("hashchange", accountsHash);

$("view").addEventListener("click", (e) => {
  if (!e.target.closest("#view-body")) return;
  if (e.target.closest("[data-overview]")) { MB._settingsFocus = true; return void MB.openSettings(); }
  const t = e.target.closest("[data-stab]");
  if (!t) return;
  // A row or list item opens its page. A title inside a page only marks that section (and brings it into view).
  if (t.dataset.page) { MB._settingsTab = t.dataset.stab; MB._settingsFocus = true; return void MB.rerenderView(); }
  MB._settingsTab = t.dataset.stab;
  $("view-body").querySelectorAll(".sbody [data-stab]").forEach((x) => x.classList.toggle("on", x === t));
  t.scrollIntoView({ block: "start", behavior: "smooth" });
});
// Phone: an older reply shows its Copy / Read aloud / React buttons after a tap on its words (tidy.css keeps them folded until then, so a long
// chat is not a column of button rows). The newest reply always shows its own. One reply open at a time; a second tap folds it again.
$("messages").addEventListener("click", (e) => {
  if (e.target.closest("a, button, input, textarea, select, summary, label, .mb-card, .actions")) return;
  const row = e.target.closest(".msg-row.bot");
  if (!row || String(window.getSelection?.() || "").trim()) return;
  const was = row.classList.contains("acts-open");
  for (const r of $("messages").querySelectorAll(".msg-row.acts-open")) r.classList.remove("acts-open");
  row.classList.toggle("acts-open", !was);
});
// Group chat, same idea: a tap on a message's words opens its small buttons (a phone folds them under older messages, tidy-chat.css).
document.addEventListener("click", (e) => {
  const row = e.target.closest("#gc-thread .msg-row.gc-msg");
  if (!row || e.target.closest("a, button, input, textarea, select, summary, label, .actions, .gc-acts") || String(window.getSelection?.() || "").trim()) return;
  const was = row.classList.contains("acts-open");
  for (const r of document.querySelectorAll("#gc-thread .msg-row.acts-open")) r.classList.remove("acts-open");
  row.classList.toggle("acts-open", !was);
});
// Clicks inside custom cards go to their module.
$("messages").addEventListener("click", (e) => {
  const card = e.target.closest(".mb-card");
  if (!card) return;
  const c = MB._cards.find((x) => x.id === card.dataset.card);
  const m = messages[activeId]?.find((x) => x.id === +card.dataset.id);
  if (c?.onClick && m) c.onClick(e, m, card);
}, true);
// Phone: one pane at a time. The back arrow returns to the list.
// A page opened from More goes back to More. A chat goes back to the Bot list.
document.addEventListener("click", (e) => {
  if (!e.target.closest("[data-mobile-back]")) return;
  // VectoCode Settings on a phone: one step back (section, then Settings list, then the project).
  if (e.target.closest("#view") && MB.state.view === "code" && MB.codeBack?.()) return;
  // On a phone, a Settings page goes back to the Settings overview first.
  if (e.target.closest("#view") && MB.state.view === "settings" && MB._settingsTab && MB.narrow()) return void MB.openSettings();
  // The notes page opened from Memory goes back to Memory (then Memory goes back to More or Today as usual).
  if (e.target.closest("#view") && MB.state.view === "notes" && MB.notes?.backTo) { const to = MB.notes.backTo; MB.notes.backTo = null; return MB.openView(to); }
  // Spaces opened from the Library's tab: back goes to the Library.
  if (e.target.closest("#view") && MB.state.view === "spaces" && hasView("library")) return MB.openView("library");
  // A page opened from More (Costs, Settings) goes back to More.
  if (moreFrom && e.target.closest("#view") && MB.state.view && MB.state.view !== "more") { moreFrom = false; return MB.openView("more"); }
  // A page opened from Today (Settings, Activity, Memory ...) goes back to Today. A chat goes back to the Bot list.
  if (e.target.closest("#view") && MB.state.view && hasView("waiting") && MB.state.view !== "waiting") return MB.openView("waiting");
  document.querySelector(".app").classList.remove("mobile-main");
});
$("tabbar").addEventListener("click", (e) => {
  const t = e.target.closest("[data-tab]")?.dataset.tab;
  if (!t) return;
  moreFrom = false;
  if (MB.notes) MB.notes.backTo = null;
  if (t === "bots") document.querySelector(".app").classList.remove("mobile-main");
  else MB.openView(t);
});
// A phone's top bar carries search only. Costs, Apps, Vault and Settings sit on the More page.
$("view-actions").addEventListener("click", (e) => {
  if (e.target.closest("[data-phone-search]")) MB.openPalette();
});
MB.command({ id: "new-bot", title: "New Bot", run: () => openNewBot() });

// A Bot with something waiting on you shows the amber dot. The Waiting page owns the list; here we only
// count its open items per Bot (from /api/waiting, redone on each "waiting" event). Without it nothing is "needs".
let waitingBy = {};
async function loadWaiting() {
  let data;
  try { data = await api("GET", "/api/waiting"); } catch { return; }
  const next = {};
  for (const it of data.open || []) if (it.botId) next[it.botId] = (next[it.botId] || 0) + 1;
  if (JSON.stringify(next) === JSON.stringify(waitingBy)) return;
  waitingBy = next;
  render(true);
}
MB.needs((b) => waitingBy[b.id] || 0);
MB.on("waiting", loadWaiting);
MB.on("activity", soonDoing);
let taskTimer = null;
MB.on("activity", (e) => {
  if (e.kind !== "task_done" && e.kind !== "task_failed" && e.kind !== "task_stopped" && e.kind !== "task_started") return;
  clearTimeout(taskTimer);
  taskTimer = setTimeout(() => { if (activeId) loadTasks(activeId); }, 1200);
});

// "Finished · $0.18" on a task's last line becomes "Done · $0.18" on the Bot's cell for a while.
MB.on("activity", (e) => {
  if (e.kind !== "task_done" || !e.botId) return;
  doneLine[e.botId] = { text: "Done", at: Date.now() }; // the state only; today's cost sits beside it in the header
  renderSidebar(); renderPill();
});
MB.on("activity", (e) => { if (e.kind === "task_done" || e.kind === "task_failed" || e.kind === "task_stopped") { clearTimeout(MB._spendTimer); MB._spendTimer = setTimeout(loadSpend, 2000); } });
addEventListener("load", () => setTimeout(accountsHash, 300));
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !$("ai-add").hidden) { e.stopPropagation(); closeAiAdd(); } }, true);

// Leaving or reloading the page stops a sign-in that is still waiting on the server.
const aiaLeave = () => { if (!aia.signin) return; const u = `/api/providers/${encodeURIComponent(aia.signin.id)}/signin/cancel`; let ok = false; try { ok = navigator.sendBeacon(u); } catch {} if (!ok) { try { fetch(u, { method: "POST", keepalive: true, credentials: "same-origin" }); } catch {} } };
addEventListener("pagehide", aiaLeave);
addEventListener("beforeunload", aiaLeave);
