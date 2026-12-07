// MegaBots redesign, round 3: clickable prototype with made-up data. Not production code.
// Open index.html. For still pictures: index.html?s=<preset> (add &phone=1 for the phone layout).

// ---------- Bot avatars (same drawing code as web/app.js) ----------
const DARK = "#141414";
const rect = (x, y, w, h, rx, f) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${rx}" fill="${f}"/>`;
const circ = (cx, cy, r, f) => `<circle cx="${cx}" cy="${cy}" r="${r}" fill="${f}"/>`;
const ell = (cx, cy, rx, ry, f, rot = 0) => `<ellipse cx="${cx}" cy="${cy}" rx="${rx}" ry="${ry}" fill="${f}" transform="rotate(${rot} ${cx} ${cy})"/>`;
const path = (d, f, round = 0) => `<path d="${d}" fill="${f}"${round ? ` stroke="${f}" stroke-width="${round}" stroke-linejoin="round"` : ""}/>`;
const tilt = (deg, s) => `<g transform="rotate(${deg} 24 24)">${s}</g>`;
const nub = (x, y, h, f) => rect(x - 1.3, y - h, 2.6, h + 2, 1.3, f) + circ(x, y - h, 3, f);
const visor = (k) => (x, y, w, h) => {
  const s = h / 12, g = w * 0.22, eye = (ex) => rect(ex - 1.5 * s, y - 2.9 * s, 3 * s, 5.8 * s, 1.5 * s, k);
  return rect(x - w / 2, y - h / 2, w, h, h / 2, DARK) + eye(x - g) + eye(x + g);
};
const GEAR = Array.from({ length: 97 }, (_, i) => {
  const a = (i / 96) * Math.PI * 2, r = 18.5 + 2.6 * Math.cos(8 * a);
  return `${i ? "L" : "M"}${(24 + r * Math.sin(a)).toFixed(2)} ${(24 - r * Math.cos(a)).toFixed(2)}`;
}).join("") + "Z";
const SHAPES = {
  waddle: (k, f) => nub(24, 9, 3, k) + ell(16.5, 41, 5.5, 3, k) + ell(31.5, 41, 5.5, 3, k) + circ(24, 24, 16.5, k) + f(24, 24, 23, 12),
  drop: (k, f) => path("M24 6c9 0 15 12 17 22 2 10-6 15-17 15S5 38 7 28C9 18 15 6 24 6z", k) + f(24, 27, 22, 12),
  cloud: (k, f) => nub(26, 12, 6, k) + circ(15, 27, 10, k) + circ(26, 22, 12, k) + circ(35, 29, 9, k) + rect(5, 27, 38, 15, 7.5, k) + f(24, 30, 22, 11),
  bean: (k, f) => nub(20, 9, 5, k) + ell(24, 26, 20, 14, k, -12) + f(24, 26, 23, 12),
  onigiri: (k, f) => path("M24 9L41 38H7Z", k, 12) + f(24, 30, 20, 11),
  peanut: (k, f) => nub(24, 11, 4, k) + circ(15, 26, 12, k) + circ(33, 26, 12, k) + rect(15, 17, 18, 18, 0, k) + f(24, 25, 26, 12),
  pebble: (k, f) => path("M9 16C13 8 30 4 38 11s7 22-3 29-26 5-29-7c-1-6 1-13 3-17z", k) + f(25, 25, 23, 12),
  square: (k, f) => tilt(12, nub(24, 9, 4, k) + rect(8, 9, 32, 32, 12, k) + f(24, 25, 22, 12)),
  jelly: (k, f) => tilt(18, ell(24, 25, 13.5, 19, k) + f(24, 22, 19, 11)),
  gem: (k, f) => path("M24 7L40.5 18.5L34.5 40H13.5L7.5 18.5Z", k, 9) + f(24, 26, 22, 12),
  gear: (k, f) => path(GEAR, k) + f(24, 24, 24, 12),
  heart: (k, f) => path("M24 42L7 25A9.5 9.5 0 0 1 24 13A9.5 9.5 0 0 1 41 25Z", k, 6) + f(24, 25, 22, 11),
};
const av = (b, size) => `<svg class="avatar" viewBox="0 0 48 48" width="${size}" height="${size}" style="overflow:visible" aria-hidden="true">${SHAPES[b.shape](b.color, visor(b.color))}</svg>`;

// ---------- Icons ----------
const I = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
const ic = {
  home: I('<path d="M4 10.5L12 4l8 6.5V19a1 1 0 0 1-1 1h-4.5v-5.5h-5V20H5a1 1 0 0 1-1-1z"/>'),
  search: I('<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>'),
  plus: I('<path d="M12 5v14M5 12h14"/>'),
  inbox: I('<path d="M4 13l2.5-7.5h11L20 13v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z"/><path d="M4 13h4.5l1 2.5h5l1-2.5H20"/>'),
  review: I('<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M8.5 12.2l2.4 2.4 4.6-4.8"/>'),
  pulse: I('<path d="M3 12h4l2.5-6 4 12 2.5-6h5"/>'),
  repeat: I('<path d="M4 11V9a3 3 0 0 1 3-3h11l-3-3M20 13v2a3 3 0 0 1-3 3H6l3 3"/>'),
  folder: I('<path d="M3.5 7a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8A1.5 1.5 0 0 1 20.5 9.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z"/>'),
  book: I('<path d="M5 4.5h9.5A3.5 3.5 0 0 1 18 8v11.5H8.5A3.5 3.5 0 0 1 5 16z"/><path d="M5 16a3.5 3.5 0 0 1 3.5-3.5H18"/>'),
  gear: I('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>'),
  grid: I('<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>'),
  panel: I('<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M14.5 4.5v15"/>'),
  x: I('<path d="M6 6l12 12M18 6L6 18"/>'),
  chev: I('<path d="M6 9l6 6 6-6"/>'),
  right: I('<path d="M9 6l6 6-6 6"/>'),
  back: I('<path d="M15 6l-6 6 6 6"/>'),
  more: I('<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>'),
  mic: I('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>'),
  up: I('<path d="M12 19V5M6 11l6-6 6 6"/>'),
  clip: I('<path d="M19 11.5l-7 7a4.5 4.5 0 0 1-6.4-6.4l7.5-7.5a3 3 0 0 1 4.3 4.3l-7.5 7.5a1.5 1.5 0 0 1-2.2-2.2l6.8-6.8"/>'),
  hand: I('<path d="M5 4l5.5 15 2.2-6.3L19 10.5z"/>'),
  grow: I('<path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7"/>'),
  check: I('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
  file: I('<path d="M7 3.5h7l4 4V20a.5.5 0 0 1-.5.5h-10A.5.5 0 0 1 7 20z"/><path d="M14 3.5v4h4M10 12h5M10 15.5h5"/>'),
  image: I('<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.5"/><path d="M4.5 17l5-4.5 3.5 3 2.5-2 4 3.5"/>'),
  download: I('<path d="M12 4v11M7 10.5l5 5 5-5M5 19.5h14"/>'),
  open: I('<path d="M14 5h5v5M19 5l-8 8M11 6H6a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1v-5"/>'),
  chat: I('<path d="M5 6a1.5 1.5 0 0 1 1.5-1.5h11A1.5 1.5 0 0 1 19 6v8.5a1.5 1.5 0 0 1-1.5 1.5H11l-4.5 3.5V16A1.5 1.5 0 0 1 5 14.5z"/>'),
  pin: I('<path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"/>'),
  edit: I('<path d="M4 20l1-4L16 5l3 3L8 19z"/>'),
  trash: I('<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>'),
  bots: I('<rect x="5" y="8" width="14" height="10" rx="3"/><path d="M12 8V5M9.5 12.5v1.5M14.5 12.5v1.5"/>'),
  menu: I('<path d="M4 7h16M4 12h16M4 17h16"/>'),
  bolt: I('<path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/>'),
  moon: I('<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>'),
  keys: I('<rect x="3" y="6.5" width="18" height="11" rx="2"/><path d="M7 10.5h.01M11 10.5h.01M15 10.5h.01M8 14h8"/>'),
  info: I('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01"/>'),
  phone: I('<rect x="7.5" y="3.5" width="9" height="17" rx="2"/><path d="M11 17.5h2"/>'),
  monitor: I('<rect x="3.5" y="4.5" width="17" height="11.5" rx="1.5"/><path d="M9 20h6M12 16v4"/>'),
};
const star = '<svg class="star" viewBox="0 0 24 24" aria-label="Main Bot"><path d="M12 2l3 7 7 .6-5.3 4.7 1.6 7.2L12 17.8 5.7 21.5l1.6-7.2L2 9.6 9 9z"/></svg>';
const logo = '<svg viewBox="0 0 20 20" aria-hidden="true"><rect width="20" height="20" rx="6" fill="#f1f2f4"/><circle cx="10" cy="6.4" r="2.1" fill="#0b0c0e"/><circle cx="6.1" cy="12.9" r="2.1" fill="#0b0c0e"/><circle cx="13.9" cy="12.9" r="2.1" fill="#0b0c0e"/></svg>';

// ---------- Made-up data ----------
const BOTS = [
  { id: "a", name: "Anchor", title: "Chief of staff", color: "#3b82f6", shape: "waddle", primary: true, scene: "cal", url: "calendar.example.com/week" },
  { id: "d", name: "Do-it-all", title: "Generalist", color: "#4cc06a", shape: "gear", scene: "code", url: "portal.example.com/verify" },
  { id: "s", name: "Scout", title: "Researcher", color: "#e64a9c", shape: "drop", scene: "art", url: "example.org/workshop-venues" },
  { id: "m", name: "Muse", title: "Writer", color: "#8b5cf6", shape: "cloud", scene: "doc", url: "docs.example.com/newsletter" },
];
const bot = (id) => BOTS.find((b) => b.id === id);
const ROOM = { name: "Workshop launch", goal: "Fill 40 seats for the Dec 4 workshop.", lead: "a", spent: "0.42", cap: "3.00" };
const W = {
  w3: { bot: "s", kind: "Decision", title: "Choose the venue for the workshop", ago: "9 min", room: true, frees: "Unblocks 2 jobs" },
  w2: { bot: "d", kind: "Needs your hands", title: "Type the 6-digit code from your phone", ago: "2 min", frees: "Unblocks Do-it-all" },
  w1: { bot: "a", kind: "Approval", title: "Accept Lena's invite for Thursday at 10:00", ago: "3 min", left: 1694,
    teach: "Always OK to accept invites that don't clash?" },
  w4: { bot: "m", kind: "Review", title: "Thursday's newsletter is ready", ago: "1 hr", room: true },
};
const STEPS = {
  a: ["Accepted Lena's invite", "Opened your calendar", "Moving your focus block to 11:00", "Adding the video link", "Tidying the rest of Thursday"],
  s: ["Opened the Roma Norte studio page", "Checked Dec 4 is still free", "Booking a visit at the venue"],
  d: ["Opened the lease portal", "Filled in the renewal form", "Stopped at a sign-in code"],
  m: ["Saved newsletter-draft.md", "Asked Scout to check it", "Sent version 2 for your review"],
};
const R = [
  { id: "r1", bot: "s", title: "Workshop landing page", kind: "Web page", v: 3, when: "9:12 AM", status: "review", art: "land" },
  { id: "r2", bot: "m", title: "Thursday newsletter", kind: "Doc", v: 2, when: "7:45 AM", status: "review", art: "doc" },
  { id: "r3", bot: "d", title: "Monthly money dashboard", kind: "Dashboard", v: 1, when: "Yesterday", status: "approved", art: "dash" },
  { id: "r4", bot: "a", title: "Workshop launch plan", kind: "Board", v: 4, when: "Nov 14", status: "approved", art: "board" },
  { id: "r5", bot: "m", title: "Workshop logo ideas", kind: "Image", v: 1, when: "Nov 13", status: "changes", art: "logo" },
  { id: "r6", bot: "s", title: "Speaker one-pager", kind: "Doc", v: 2, when: "Nov 12", status: "approved", art: "doc" },
];

// ---------- State ----------
const S = { route: "today", panel: null, big: false, control: false, res: {}, sel: null, teach: null, taught: false, typed: false, step: 2,
  rsel: "r2", rdev: "desktop", rdone: {}, palette: false, newbot: false, phone: false, notes: false };
const openItems = () => Object.keys(W).filter((id) => !S.res[id]);
const reviewOpen = () => R.filter((r) => r.status === "review" && !S.rdone[r.id]).length;
const itemOf = (b) => openItems().find((id) => W[id].bot === b.id);
function stateOf(b) {
  if (itemOf(b)) return "needs";
  return b.id === "m" ? "idle" : "working";
}
function previewOf(b) {
  const it = itemOf(b);
  if (it) return { w1: "Waiting for your OK", w2: "Needs your hands for a sign-in code", w4: "The newsletter is ready for you", w3: "Waiting for you to choose a venue" }[it];
  if (b.id === "a") return STEPS.a[Math.min(S.step, 4)];
  if (b.id === "d") return "Submitting the lease renewal";
  if (b.id === "s") return "Booking a visit at the venue";
  return "";
}
const timeOf = (b) => ({ a: "0:42", d: "0:05", s: "0:12", m: "" }[b.id]);
const avp = (b, size) => `<span class="av ${size < 24 ? "sm" : ""}" style="--c:${b.color}">${av(b, size)}<i class="p ${stateOf(b)}"></i></span>`;
const fmt = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

// ---------- The Bot's screen ----------
const lines = (ws, cls = "") => ws.map((w) => `<div class="ln ${cls}" style="width:${w}%"></div>`).join("");
const CAL = [
  '<i class="ev" style="top:8%;height:16%"></i><i class="ev g" style="top:44%;height:22%"></i>',
  '<i class="ev y" style="top:20%;height:12%"></i><i class="ev" style="top:58%;height:18%"></i>',
  '<i class="ev g" style="top:10%;height:30%"></i>',
  '<i class="ev hot" style="top:26%;height:15%"></i><i class="ev y" style="top:50%;height:20%"></i><i class="ev" style="top:76%;height:12%"></i>',
  '<i class="ev" style="top:34%;height:14%"></i>',
];
function scene(b) {
  if (b.scene === "cal") return `<div class="ln h" style="width:26%"></div><div class="d-cal">${CAL.map((c) => `<div>${c}</div>`).join("")}</div>`;
  if (b.scene === "code") {
    const code = S.typed ? "481207" : "";
    return `<div class="d-code"><b>Two-step verification</b><small>Enter the 6-digit code we sent to your phone.</small>
      <div class="boxes">${[0, 1, 2, 3, 4, 5].map((i) => `<i class="${!S.typed && i === 0 ? "f" : ""}">${code[i] || ""}</i>`).join("")}</div><div class="go"></div></div>`;
  }
  if (b.scene === "art") return `<div class="d-art"><div><div class="ln h" style="width:72%"></div>${lines([94, 88])}<div class="img"></div>${lines([96, 90])}<mark style="width:64%"></mark>${lines([92, 70])}</div><div>${lines([80, 60, 86, 52, 74, 66])}</div></div>`;
  return `<div class="d-doc"><div class="ln h" style="width:58%"></div>${lines([96, 92, 88, 60])}<div style="height:.5em"></div>${lines([94, 90, 97, 82, 40])}</div>`;
}
function desk(b, o = {}) {
  const st = stateOf(b), off = st === "idle";
  const cursor = st === "working" && !o.thumb
    ? `<div class="d-cursor" style="--c:${b.color}"><svg viewBox="0 0 24 24"><path d="M5 3l14 8-6 1.6L10 19z" fill="${b.color}" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg><span>${b.name}</span></div>` : "";
  return `<div class="desk ${off ? "off" : ""}"><div class="desk-in"><div class="d-wall"></div>
    <div class="d-win"><div class="d-bar"><i></i><i></i><i></i><span class="d-url">${b.url}</span></div><div class="d-body">${scene(b)}</div></div>
    <div class="d-task"><b class="s"></b><i class="on"></i><i></i><i></i><span>9:31 AM</span></div>${cursor}</div>
    ${off ? `<div class="state"><div>${ic.moon}Asleep</div></div>` : ""}</div>`;
}
function stepsHtml(b, max = 99) {
  const all = STEPS[b.id], st = stateOf(b);
  let list = all.slice();
  if (b.id === "a") list = all.slice(0, Math.min(S.step, 4) + 1);
  if (b.id === "d" && S.res.w2) list = [...all.slice(0, 2), "You typed the sign-in code", "Submitting the lease renewal"];
  if (b.id === "s" && S.res.w3) list = [...all.slice(0, 2), "You chose the Roma Norte studio", "Booking a visit"];
  const live = st === "working";
  return list.slice(-max).map((t, i, arr) => {
    const now = i === arr.length - 1;
    return `<div class="step ${now ? "now" : ""}">${now && live ? `<i class="spin" style="--c:${b.color}"></i>` : now && st === "needs" ? `<i class="live-dot" style="--c:var(--signal);margin:0 4px"></i>` : ic.check}<span>${t}${now && live ? "…" : ""}</span></div>`;
  }).join("");
}

// ---------- Ask cards: approval, needs-your-hands, decision ----------
function askContent(id) {
  if (id === "w1") return `<div class="invite"><div class="cal"><b>19</b><span>THU</span></div><div><div class="t">Interview with Lena Ortiz</div><div class="s">Thursday, Nov 19 · 10:00 to 10:45 AM · Video call</div></div></div>
    <div class="why">${ic.info}No clashes. Your focus block moves to 11:00.</div>`;
  if (id === "w2") return `<div class="hands-grid"><p class="d" style="margin:0">The lease portal sent a code to your phone. Do-it-all can't see it, so it stopped and kept the page open for you.</p><div class="shot">${desk(bot("d"), { thumb: true })}</div></div><div style="height:14px"></div>`;
  if (id === "w4") return `<div class="rev"><button class="pv" data-act="ropen:r2" title="Open it">${art("doc")}</button><div><p class="d" style="margin:0 0 10px">Version 2 has a shorter intro and the workshop date.</p>
      <div class="second">${av(bot("s"), 18)}<span><b>Scout checked it</b> on a different AI. One note: the footer says Dec 5, the intro says Dec 4.</span></div></div></div>`;
  return `<p class="d">Both are free on Dec 4 and under budget.</p><div class="opts">
      <button class="opt" data-act="res:w3:picked"><kbd>1</kbd><div><div class="t">Roma Norte studio</div><div class="s">40 seats · natural light · 10 min from the metro</div></div><span class="mono">$380</span></button>
      <button class="opt" data-act="res:w3:picked"><kbd>2</kbd><div><div class="t">Condesa terrace</div><div class="s">60 seats · outdoors · needs a rain plan</div></div><span class="mono">$450</span></button></div>`;
}
function askButtons(id) {
  if (id === "w1") return `<button class="btn primary" data-act="res:w1:approved">Approve<kbd>A</kbd></button><button class="btn" data-act="res:w1:denied">Deny<kbd>D</kbd></button>`;
  if (id === "w2") return `<button class="btn signal" data-act="hands">${ic.hand}Take control</button>`;
  if (id === "w4") return `<button class="btn primary" data-act="res:w4:approved">Approve<kbd>A</kbd></button><button class="btn" data-act="res:w4:changes">Ask for changes</button><button class="btn ghost" data-act="ropen:r2">Open it</button>`;
  return "";
}
function receiptHtml(id, how) {
  const t = { "w1:approved": "<b>You approved.</b> Anchor accepted the invite.", "w1:denied": "<b>You said no.</b> Anchor declined the invite.",
    "w2:done": "<b>You typed the code.</b> Do-it-all carried on.", "w3:picked": "<b>You chose the Roma Norte studio.</b> Scout is booking a visit.",
    "w4:approved": "<b>You approved the newsletter.</b> Muse marked it final.", "w4:changes": "<b>You asked for changes.</b> Muse is on it." }[`${id}:${how}`];
  return `${how === "denied" ? ic.x : ic.check}<span>${t}</span><span class="mono">9:32 AM</span>`;
}
function ask(id) {
  const w = W[id], r = S.res[id];
  return `<div class="ask ${r ? "done" : ""} ${r === "denied" ? "denied" : ""}" data-w="${id}">
    <div class="ask-head"><span class="lbl"><i class="live-dot" style="--c:var(--signal)"></i>${w.kind}</span><span class="spacer"></span>${w.left ? `<span class="left" data-down="${w.left}">${fmt(w.left)} left</span>` : ""}</div>
    <div class="ask-fold"><div><div class="ask-body"><h4>${w.title}</h4>${askContent(id)}<div class="btns">${askButtons(id)}</div></div></div></div>
    <div class="receipt">${r ? receiptHtml(id, r) : ""}</div></div>`;
}

// ---------- Sidebar ----------
const NAV = [["today", "Today", ic.home], ["library", "Library", ic.folder]];
const navCount = (id) => id === "today" ? `<i class="count signal ${openItems().length ? "" : "zero"}" style="font-style:normal">${openItems().length}</i>` : "";
const isOn = (id) => S.route === id || (id === "library" && S.route === "review-item");
const navItem = ([id, t, icon]) => `<button class="nav-item ${isOn(id) ? "active" : ""}" data-go="${id}" title="${t}">${icon}<span>${t}</span>${navCount(id)}</button>`;
function botRow(b, size = 26) {
  const st = stateOf(b), line = st !== "idle";
  return `<button class="bot-row ${line ? "" : "quiet"} ${S.route === "bot:" + b.id ? "active" : ""}" data-go="bot:${b.id}" style="--c:${b.color}" title="${b.name}">${avp(b, size)}
    <div class="meta"><div class="name">${b.name}${b.primary ? star : ""}</div>${line ? `<div class="preview ${st}">${previewOf(b)}</div>` : ""}</div></button>`;
}
const stack = (ids, size = 18) => `<span class="stack">${ids.map((id) => av(bot(id), size)).join("")}</span>`;
const roomNeeds = () => openItems().filter((id) => W[id].room);
function roomLine() {
  const n = roomNeeds();
  if (n.includes("w3")) return ["needs", "Waiting for you to choose a venue"];
  if (n.includes("w4")) return ["needs", "The newsletter is ready for you"];
  return ["working", "3 Bots working · nothing needs you"];
}
function roomRow() {
  const [st, line] = roomLine();
  return `<button class="bot-row room-row ${S.route === "room" ? "active" : ""}" data-go="room" style="--c:${BOTS[0].color}" title="${ROOM.name}">${stack(["a", "s", "m"], S.phone ? 18 : 12)}
    <div class="meta"><div class="name">${ROOM.name}</div><div class="preview ${st}">${line}</div></div></button>`;
}
const quietRoom = (name, ids) => `<button class="bot-row room-row quiet" data-act="otherroom" title="${name}">${stack(ids, S.phone ? 18 : 12)}<div class="meta"><div class="name">${name}</div></div></button>`;
function sidebar(rail) {
  return `<aside class="sidebar ${rail ? "rail" : ""}">
    <div class="sb-brand">${logo}<b>MegaBots</b><span class="spacer"></span><button class="icon-btn sm" data-act="palette" title="Ask or search (Ctrl K)">${ic.search}</button></div>
    <div class="sb-scroll" style="padding-top:4px">${NAV.map(navItem).join("")}<div class="rail-sep"></div>
      <div class="sb-label"><span class="eyebrow">Bots</span><button class="icon-btn sm" title="New Bot" data-act="newbot">${ic.plus}</button></div>
      ${BOTS.map((b) => botRow(b)).join("")}
      <div class="sb-label"><span class="eyebrow">Rooms</span><button class="icon-btn sm" title="New room" data-act="newroom">${ic.plus}</button></div>
      ${roomRow()}${quietRoom("YouTube channel", ["m", "s"])}${quietRoom("Personal website", ["d", "m"])}</div>
    <div class="sb-foot"><div class="me">R</div><div class="who">Rob</div><button class="icon-btn ${S.route === "prefs" ? "on" : ""}" title="Settings" data-go="prefs">${ic.gear}</button></div>
  </aside>`;
}
const topbar = (title, sub = "", actions = "", back = "") => `<header class="topbar ${back ? "back" : ""}">${back ? `<button class="icon-btn" data-go="${back}" aria-label="Back">${ic.back}</button>` : ""}<h1>${title}</h1>${sub ? `<span class="sub">${sub}</span>` : ""}<span class="spacer"></span>${actions}</header>`;
const sec = (title, right = "") => `<div class="sec"><h2>${title}</h2><span class="spacer"></span>${right}</div>`;
const sel = (label) => `<button class="btn sm">${label}${ic.chev}</button>`;

// ---------- Today: the one page ----------
const box = () => `<div class="dispatch" data-act="palette"><span class="ph">Ask for anything, or search</span>${S.phone ? "" : `<span class="pick">${av(BOTS[0], 16)}Anchor picks who</span>`}<span class="send">${ic.up}</span></div>`;
function teachLine() {
  if (!S.teach) return "";
  const w = W[S.teach];
  return `<div class="teach enter">${ic.check}<span class="q"><b>Done.</b> ${w.teach}</span><button class="btn sm" data-act="teach:yes">Yes, stop asking</button><button class="btn ghost sm" data-act="teach:no">Keep asking</button></div>`;
}
function quick(id) {
  if (id === "w1") return `<button class="btn sm" data-act="res:w1:approved">Approve</button><button class="btn ghost sm" data-act="res:w1:denied">Deny</button>`;
  if (id === "w4") return `<button class="btn sm" data-act="res:w4:approved">Approve</button><button class="btn ghost sm" data-act="ropen:r2">Open</button>`;
  if (id === "w2") return `<button class="btn sm" data-act="hands">${ic.hand}Take control</button>`;
  return `<button class="btn sm" data-act="sel:w3">Choose</button>`;
}
const roomChip = () => `<button class="chip room-chip" data-go="room">${ROOM.name}</button>`;
const qrow = (q) => { const w = W[q], b = bot(w.bot); return `<div class="row qrow" data-w="${q}"><button class="qmain" data-act="sel:${q}">${av(b, 22)}<div class="grow"><div class="title ell">${w.title}</div><div class="sub ell">${b.name} · ${w.kind}${w.frees ? ` · <em>${w.frees}</em>` : ""}</div></div></button>${w.room && S.route !== "room" && !S.phone ? roomChip() : ""}<div class="qacts">${quick(q)}</div></div>`; };
function deck() {
  const open = openItems();
  if (!open.length) {
    const w = BOTS.filter((b) => stateOf(b) === "working").map((b) => b.name);
    return `${teachLine()}<div class="clear enter"><span class="bob">${av(BOTS[0], 64)}</span><div class="t">All clear.</div><div class="s">Nothing needs you. ${w.length ? `${w.slice(0, -1).join(", ")}${w.length > 1 ? " and " : ""}${w.slice(-1)} ${w.length > 1 ? "are" : "is"} working.` : ""}</div></div>`;
  }
  if (!open.includes(S.sel)) S.sel = open[0];
  const id = S.sel, w = W[id], b = bot(w.bot), i = open.indexOf(id), rest = open.filter((x) => x !== id);
  return `<div class="deck-head"><h2>Needs you</h2><span class="pager">${i + 1} of ${open.length}</span><span class="spacer"></span>${open.length > 1 ? `<button class="icon-btn sm" data-act="deck:-1" title="Previous (K)">${ic.back}</button><button class="icon-btn sm" data-act="deck:1" title="Next (J)">${ic.right}</button>` : ""}</div>
    ${teachLine()}
    <div class="next deck enter" data-w="${id}"><div class="next-top"><span class="who">${av(b, 18)}${b.name}</span><span class="lbl">${w.kind}</span>${w.room ? roomChip() : ""}<span class="spacer"></span>${w.left ? `<span class="left" data-down="${w.left}">${fmt(w.left)} left</span>` : w.frees ? `<span class="frees">${ic.bolt}${w.frees}</span>` : ""}</div>
      <h3>${w.title}</h3>${askContent(id)}<div class="btns">${askButtons(id)}</div></div>
    ${rest.length ? `<div class="also"><div class="sec"><h2>Also needs you</h2><span class="pager">answer right here</span></div><div class="card">${rest.map(qrow).join("")}</div></div>` : ""}`;
}
function workingNow() {
  const list = BOTS.filter((b) => stateOf(b) === "working");
  if (!list.length) return "";
  return `<section>${sec("Working now")}<div class="card">${list.map((b) => `<button class="row wrow" data-go="bot:${b.id}" data-open="screen" style="--c:${b.color}">${avp(b, 24)}<div class="grow"><div class="title">${b.name}</div><div class="sub ell" ${b.id === "a" ? 'data-now="a"' : ""}>${previewOf(b)}</div></div><span class="mono t">${timeOf(b)}</span><span class="btn ghost sm">${ic.monitor}Watch</span></button>`).join("")}</div></section>`;
}
const story = () => `<section>${sec("Earlier today", `<button class="more" data-go="activity">Everything${ic.right}</button>`)}<div class="card feed">
    ${feedRow("9:02", BOTS[2], "<b>Scout</b> found two venues for the workshop")}
    ${feedRow("8:40", BOTS[1], "<b>Do-it-all</b> filled in the lease renewal form")}
    ${feedRow("8:00", BOTS[0], "<b>Anchor</b> sent your morning briefing")}
    ${feedRow("7:45", BOTS[3], "<b>Muse</b> finished the newsletter, version 2")}</div></section>`;
function today() {
  return `${S.phone ? `<header class="topbar"><span style="display:flex;width:22px">${logo}</span><h1>MegaBots</h1><span class="spacer"></span><button class="icon-btn" data-act="palette" aria-label="Ask or search">${ic.search}</button><button class="icon-btn" data-go="prefs" aria-label="Settings">${ic.gear}</button></header>` : ""}
  <div class="scroll"><div class="today">
    <header class="hero enter"><div class="eyebrow">Mon 16 Nov · 9:31 AM</div><h1>Good morning, Rob.</h1>${box()}</header>
    <section id="deck">${deck()}</section>
    ${workingNow()}
    ${story()}
  </div></div>`;
}

// ---------- A room: several Bots, one goal, one lead ----------
const AI = { a: "Claude", s: "Gemini", m: "ChatGPT", d: "Claude" };
const note = (from, to, type, text, file = "") => `<div class="rn"><span class="ft">${av(bot(from), 18)}${to ? `<i>${ic.right}</i>${to === "you" ? '<span class="me sm">R</span>' : av(bot(to), 18)}` : ""}</span><span class="ty t-${type.toLowerCase().replace(/ /g, "-")}">${type}</span><span class="tx">${text}${file ? ` <span class="chip mono">${ic.file}${file}</span>` : ""}</span></div>`;
function room() {
  const venue = !S.res.w3, news = !S.res.w4, needs = roomNeeds();
  const P = [
    ["Find a venue", "s", venue ? ["needs", "Needs you: choose one"] : ["done", "Done · Roma Norte studio"]],
    ["Write the newsletter", "m", news ? ["needs", "Ready for you to review"] : ["done", "Done · version 2"]],
    ["Build the sign-up page", "d", venue ? ["wait", "Waiting on the venue"] : ["work", "Working"]],
    ["Draft three posts", "m", venue ? ["wait", "Waiting on the venue"] : ["work", "Working"]],
    ["Budget sheet", "d", ["done", "Done"]],
  ];
  const mark = { needs: '<i class="live-dot" style="--c:var(--signal)"></i>', work: '<i class="live-dot"></i>', wait: '<i class="dot-wait"></i>', done: ic.check };
  const dec = (who, text, how) => `<div class="row"><span style="display:flex">${av(bot(who), 20)}</span><div class="grow"><div class="title" style="font-weight:450">${text}</div><div class="sub">${how}</div></div><button class="btn ghost sm" data-act="reopen">Reopen</button></div>`;
  const all = [
    note("m", "s", "Ask", "Is the date still Dec 4?"),
    note("s", "m", "Answer", "Yes. Dec 4, both venues."),
    note("m", "a", "Proposal", "Send the newsletter Thursday at 9 AM."),
    note("d", "a", "Objection", "The sign-up page can't go live until the venue is set."),
    note("a", "", "Decision", "Thursday stays. The newsletter waits for the venue."),
    note("s", "a", "Done", "Two venues fit the budget.", "workshop-venues.pdf"),
    note("a", "you", "Needs you", "Booking a venue costs money, so this one goes to Rob."),
  ];
  return `<header class="topbar ${S.phone ? "back" : ""}">${S.phone ? `<button class="icon-btn" data-go="bots" aria-label="Back">${ic.back}</button>` : ""}<h1>${ROOM.name}</h1>${S.phone ? "" : `<span class="sub">Anchor leads</span>`}<span class="spacer"></span>
      <span class="budget" title="This room stops and asks you at $${ROOM.cap}"><span class="meter"><i style="width:14%"></i></span><span class="mono">$${ROOM.spent} of $${ROOM.cap}</span></span></header>
    <div class="scroll"><div class="today room enter">
      <div><p class="goal">${ROOM.goal}</p>
        <div class="members">${["a", "s", "m", "d"].map((id) => `<span class="member">${av(bot(id), 18)}${bot(id).name}<small>${id === ROOM.lead ? "leads · " : ""}${AI[id]}</small></span>`).join("")}</div></div>
      ${needs.length ? `<section><div class="sec"><h2>Needs you</h2><span class="pager">${needs.length}</span></div><div class="card">${needs.map(qrow).join("")}</div></section>` : ""}
      <section>${sec("The plan", `<span class="pager">${P.filter((x) => x[2][0] === "done").length} of ${P.length} done</span>`)}<div class="card plan">
        ${P.map(([t, who, [st, line]]) => `<div class="row"><span class="pm ${st}">${mark[st]}</span><div class="grow"><div class="title">${t}</div></div><span class="pl ${st}">${line}</span><span class="own">${av(bot(who), 18)}${S.phone ? "" : bot(who).name}</span></div>`).join("")}</div></section>
      <section>${sec("Decided without you", `<span class="pager">you can reopen any of these</span>`)}<div class="card">
        ${dec("a", "The newsletter goes out Thursday, and waits for the venue.", "Muse and Do-it-all disagreed. One round each, then Anchor decided.")}
        ${dec("s", "Dropped the Polanco venue.", "Over the budget you set. Scout decided alone.")}
        ${dec("a", "Muse writes the posts, not Scout.", "Anchor split the work.")}</div></section>
      <section><div class="sec"><h2>Room notes</h2><span class="pager">23 notes · 410 words${S.phone ? "" : " in total"}</span><span class="spacer"></span><button class="more" data-act="notes">${S.notes ? "Show fewer" : "Show all"}${ic.chev}</button></div><div class="card notes">
        ${(S.notes ? all : all.slice(-4)).join("")}</div>
        <p class="rules-line">Notes are 40 words at most. Only the Bot a note is sent to reads it. Long work goes in a file. Two rounds of debate, then Anchor decides. The room stops at $${ROOM.cap} and asks you.</p></section>
      <div class="dispatch" data-act="tellroom"><span class="ph">Tell the room something. Anchor reads it first.</span><span class="send">${ic.up}</span></div>
    </div></div>`;
}

// ---------- Chat ----------
function trail(b) {
  return `<div class="trail"><div class="trail-head"><i class="spin" style="--c:${b.color}"></i>Working<span class="mono" data-up="42">0:42</span><span class="spacer"></span><button class="btn ghost sm" data-act="screen">Watch</button><button class="btn ghost sm">Stop</button></div>
    <div class="steps" data-steps="${b.id}" data-max="3">${stepsHtml(b, 3)}</div></div>`;
}
const doneTrail = (t) => `<div class="trail done"><div class="trail-head">${ic.check}<span>${t}</span>${ic.right}</div></div>`;
function thread(b) {
  if (b.id === "a") return `<div class="day">Today · 9:02 AM</div><div class="msg user">Morning. Anything from Lena?</div>
    <div class="msg"><p>Yes. Lena sent an invite for <b>Thursday at 10:00</b>. Nothing clashes, so I can accept it for you.</p></div>
    ${ask("w1")}${S.res.w1 ? trail(b) : ""}`;
  if (b.id === "d") return `<div class="day">Today · 9:20 AM</div><div class="msg user">Renew the lease on the landlord's portal. The signed PDF is in the Library.</div>
    <div class="msg"><p>The renewal form is filled in and the PDF is attached. One step is left that only you can do.</p></div>${ask("w2")}
    ${S.res.w2 ? `<div class="msg"><p>Thanks, I'm in. Submitting the renewal now. I'll send you the confirmation when it lands.</p></div><div class="trail"><div class="trail-head"><i class="spin" style="--c:${b.color}"></i>Working<span class="mono" data-up="5">0:05</span><span class="spacer"></span><button class="btn ghost sm" data-act="screen">Watch</button></div><div class="steps">${stepsHtml(b, 2)}</div></div>` : ""}`;
  if (b.id === "s") return `<div class="day">Today · 9:18 AM</div><div class="msg user">Find a venue for the December workshop. Around 40 people, under $500.</div>
    <div class="msg"><p>Two places fit. Both are free on Dec 4 and under budget.</p></div>${ask("w3")}${S.res.w3 ? trail(b) : ""}`;
  return `<div class="day">Today · 7:45 AM</div><div class="msg"><p>Thursday's newsletter is ready for you. Version 2 has a shorter intro and the workshop date.</p></div>${ask("w4")}`;
}
function chat(b) {
  const st = stateOf(b), on = S.panel === "screen";
  const status = st === "working" ? `<em>Working</em>` : st === "needs" ? '<em class="needs">Needs you</em>' : "Idle";
  return `<header class="topbar ${S.phone ? "back" : ""}">${S.phone ? `<button class="icon-btn" data-go="bots" aria-label="Back">${ic.back}</button>` : ""}
      <button class="who-btn" data-act="details" title="About ${b.name}" style="--c:${b.color};min-width:0">${avp(b, 30)}<div style="min-width:0"><div class="n">${b.name}${b.primary ? star : ""}</div><div class="s ell">${b.title} · ${status}</div></div></button><span class="spacer"></span>
      <button class="btn ${on ? "on" : ""}" data-act="screen" title="Watch ${b.name}'s screen">${st === "working" && !S.phone ? `<i class="live-dot" style="--c:${b.color}"></i>` : ic.monitor}${S.phone ? "" : on ? "Watching" : "Watch"}</button></header>
    <div class="scroll chat-scroll"><div class="chat-col enter">${thread(b)}</div></div>
    <div class="composer-wrap"><div class="composer"><div class="ta">Message ${b.name}</div><div class="foot"><button class="icon-btn" title="Attach">${ic.clip}</button><button class="pick">Opus · Medium${ic.chev}</button><span class="spacer"></span><button class="icon-btn" title="Voice typing">${ic.mic}</button><span class="send">${ic.up}</span></div></div></div>`;
}

// ---------- The Bot's screen, docked beside the chat or big ----------
function screen(b) {
  const st = stateOf(b), hands = b.id === "d" && !S.res.w2, idle = st !== "working" && !hands;
  const narr = st === "working" ? `<b>${b.name} is working.</b><span data-now="${b.id}">${previewOf(b)}</span>` : hands ? `<b>${b.name} is waiting for you.</b>It stopped at a sign-in code it can't see.` : `<b>${b.name} is idle.</b>You can still use its computer.`;
  return `<aside class="sheet side screen ${st === "working" ? "working" : ""} ${hands ? "hands" : ""} ${S.control ? "mine" : ""} ${S.big || S.phone ? "big" : ""}" style="--c:${b.color}" id="screen">
    <div class="side-head">${S.phone ? `<button class="icon-btn" data-act="close-panel" aria-label="Back" style="margin-left:-12px">${ic.back}</button>` : ""}<div class="t">${av(b, 22)}<span class="n ell">${b.name}'s computer</span>
        <span class="modechip"><span class="chip mono m-watch">${st === "working" ? `<i class="live-dot" style="--c:${b.color}"></i>LIVE` : "IDLE"}</span><span class="chip mono signal m-hands">NEEDS YOUR HANDS</span><span class="chip mono you m-mine">YOU'RE DRIVING · <span data-up="0" id="ctl">0:00</span></span></span></div>
      ${S.phone ? "" : `<button class="icon-btn" title="${S.big ? "Dock beside the chat" : "Make it big"}" data-act="big">${ic.grow}</button><button class="icon-btn" title="Close" data-act="close-panel">${ic.x}</button>`}</div>
    <div class="mon-wrap"><div class="banner">${ic.hand}<div class="grow"><b>${b.name} needs your hands.</b> Type the 6-digit code from your phone, then hand back.</div>${S.phone ? "" : '<button class="btn signal sm" data-act="take">Take control</button>'}</div>
      <div class="monitor" data-act="type">${desk(b)}</div></div>
    <div class="steps-live"><div class="eyebrow">What ${b.name} is doing</div><div data-steps="${b.id}" style="display:flex;flex-direction:column;gap:9px">${stepsHtml(b)}</div></div>
    <div class="side-foot"><div class="f-watch"><div class="st">${narr}</div><button class="btn ${hands ? "signal" : "primary"} lg" data-act="take">${ic.hand}Take control</button></div>
      <div class="f-mine"><div class="st"><b>You have the mouse and keyboard.</b>${b.name} is paused. It takes a fresh look when you hand back.</div><button class="btn you lg" data-act="give">${hands ? "Done, hand back" : "Give back control"}</button></div></div>
  </aside>`;
}
function details(b) {
  const taught = S.taught && b.id === "a" ? 3 : 2;
  return `<aside class="sheet side"><div class="side-head"><div class="t">${avp(b, 30)}<div style="min-width:0"><div class="n">${b.name}</div><div style="font-size:12px;color:var(--text-3)">${b.title}</div></div></div><button class="icon-btn" title="Close" data-act="close-panel">${ic.x}</button></div>
    <div class="scroll"><div class="side-body enter">
      <div>${sec("Its job", `<button class="more">${ic.edit}Edit</button>`)}<div class="card dl"><div><div class="v">Coordination, the morning briefing, inbox and calendar. Never sends, posts or pays without a yes.</div></div></div></div>
      <div>${sec("On a schedule", `<button class="more">${ic.plus}New</button>`)}<div class="card">
        <div class="row"><div class="grow"><div class="title">Morning briefing</div><div class="sub">Weekdays at 8:00 AM</div></div><span class="switch on"></span></div>
        <div class="row"><div class="grow"><div class="title">Inbox check</div><div class="sub">Every day at 9:15 AM</div></div><span class="switch on"></span></div></div></div>
      <div>${sec("What it knows", `<button class="more" data-go="memory">All 14${ic.right}</button>`)}<div class="card">
        <div class="row" style="min-height:40px"><div class="grow" style="font-size:13px;line-height:1.5">Lena prefers mornings for calls.</div></div>
        <div class="row" style="min-height:40px"><div class="grow" style="font-size:13px;line-height:1.5">Keep messages short and lead with what needs Rob.</div></div></div></div>
      <div>${sec("What you've taught it")}<button class="card row" data-act="set:may" style="width:100%;border-top:1px solid var(--line)"><div class="grow"><div class="title">${taught} things it no longer asks about</div></div>${ic.right}</button></div>
      <div>${sec("Runs on")}<div class="card"><div class="row"><div class="grow"><div class="title">Claude Code</div><div class="sub">Its own key and its own computer</div></div><button class="btn sm">Change</button></div></div></div>
      <div style="display:flex;gap:6px"><button class="btn ghost sm">Hide ${b.name}</button><button class="btn ghost sm" style="color:var(--danger)">Delete</button></div>
    </div></div></aside>`;
}
// ---------- Review: things your Bots made ----------
function art(kind) {
  const inner = {
    land: `<div class="heroimg">${lines([52], "")}${lines([34], "s")}</div><div class="cols"><div>${lines([70, 90, 60])}</div><div>${lines([70, 90, 60])}</div><div>${lines([70, 90, 60])}</div></div>`,
    doc: `<div class="ln h" style="width:54%"></div>${lines([96, 92, 88, 64])}<div style="height:.3em"></div>${lines([94, 90, 97, 82, 90, 40])}`,
    dash: `<div class="tiles"><div></div><div></div><div></div></div><div class="bars">${[40, 62, 48, 80, 58, 92, 70].map((h) => `<i style="height:${h}%"></i>`).join("")}</div>`,
    board: `<div class="ln h" style="width:36%"></div><div class="cols"><div><i></i><i></i><i></i></div><div><i></i><i></i></div><div><i></i></div></div>`,
  }[kind];
  if (kind === "logo") return `<div class="art logo"><svg viewBox="0 0 48 48" width="34%"><circle cx="24" cy="24" r="15" fill="none" stroke="#63b0a4" stroke-width="5"/><circle cx="24" cy="24" r="5" fill="#f4f5f7"/></svg></div>`;
  return `<div class="art"><div class="art-in">${inner}</div></div>`;
}
const rstatus = (r) => S.rdone[r.id] === "approved" || r.status === "approved" ? '<span class="chip ok">Approved</span>' : S.rdone[r.id] === "changes" || r.status === "changes" ? '<span class="chip">Changes asked</span>' : '<span class="chip signal">Needs review</span>';
function reviewItem() {
  const r = R.find((x) => x.id === S.rsel), b = bot(r.bot), done = S.rdone[r.id] || (r.status !== "review" && r.status);
  return `${topbar(r.title, `${r.kind}`, `<div class="vers">${Array.from({ length: r.v }, (_, i) => `<button class="${i + 1 === r.v ? "on" : ""}">v${i + 1}</button>`).join("")}</div>`, S.back || "library")}
    <div class="rv"><div class="rv-stage"><div class="rv-tools"><div class="seg"><button class="${S.rdev === "desktop" ? "on" : ""}" data-act="rdev:desktop">${ic.monitor}Desktop</button><button class="${S.rdev === "phone" ? "on" : ""}" data-act="rdev:phone">${ic.phone}Phone</button></div><span class="spacer"></span><button class="btn ghost sm">${ic.open}Open full size</button></div>
        <div class="rv-canvas"><div class="frame ${S.rdev === "phone" ? "ph" : ""}" id="rframe">${art(r.art)}</div></div></div>
      <div class="rv-rail"><div class="body"><div>${rstatus(r)}</div><h2>${r.title}</h2><div class="by" style="display:flex;gap:8px;align-items:center;font-size:13px;color:var(--text-3);margin-top:-10px">${av(b, 18)}${b.name} · version ${r.v} · ${r.when}</div>
          <div><div class="eyebrow" style="margin-bottom:10px">What changed in v${r.v}</div><ul class="changes"><li>${ic.check}<span>Shorter headline, as you asked.</span></li><li>${ic.check}<span>Added the date and the Roma Norte venue.</span></li><li>${ic.check}<span>Sign-up button now sits above the fold on phones.</span></li></ul></div>
          <div><div class="eyebrow" style="margin-bottom:10px">Your notes</div><div class="note">Tell ${b.name} what to change…</div></div></div>
        <div class="actbar">${done ? `<span style="font-size:13px;color:var(--text-3)">${done === "approved" ? `Approved. ${b.name} can use it.` : `${b.name} is working on your changes.`}</span>` : `<button class="btn primary" data-act="rres:approved">Approve</button><button class="btn" data-act="rres:changes">Ask for changes</button>`}</div></div></div>`;
}

// ---------- Activity, Routines, Library, Memory, Settings ----------
const feedRow = (t, b, html, chip = "") => `<div class="row"><span class="time">${t}</span>${av(b, 20)}<div class="grow txt">${html}</div>${chip}</div>`;
const activity = () => `${topbar("Everything that happened", "", "", "today")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="toolbar">${sel("All Bots")}<div class="seg" data-seg>${["Everything", "Tasks", "Approvals", "Routines", "Files"].map((x, i) => `<button class="${i ? "" : "on"}">${x}</button>`).join("")}</div></div>
  <div class="eyebrow daylbl">Today</div><div class="card feed">
    ${feedRow("9:31", BOTS[1], "<b>Do-it-all</b> stopped at a sign-in code on the lease portal", '<span class="chip signal">Needs your hands</span>')}
    ${feedRow("9:28", BOTS[0], "<b>Anchor</b> asked to accept Lena's invite", '<span class="chip signal">Needs your OK</span>')}
    ${feedRow("9:20", BOTS[2], "<b>Scout</b> started: Find a venue for the December workshop")}
    ${feedRow("9:02", BOTS[1], "<b>You</b> denied: Push to a remote repository", '<span class="chip">Denied</span>')}
    ${feedRow("8:00", BOTS[0], "<b>Anchor</b> ran the routine Morning briefing", '<span class="chip">Routine</span>')}
    ${feedRow("7:45", BOTS[3], "<b>Muse</b> sent Thursday newsletter v2 for review", '<span class="chip">Review</span>')}</div>
  <div class="eyebrow daylbl">Yesterday</div><div class="card feed">
    ${feedRow("6:12", BOTS[2], "<b>Scout</b> handed off to <b>Muse</b>: Summarize the three sources")}
    ${feedRow("5:40", BOTS[1], "<b>Do-it-all</b> finished: Clean up the Downloads folder", '<span class="chip mono">$0.03</span>')}</div>
</div></div></div>`;
const rtRow = (name, when, last, on) => `<div class="row"><div class="grow"><div class="title">${name}</div><div class="sub">${when}</div></div><div class="sub mono" style="width:150px;margin:0;font-size:11.5px">${last}</div><span class="switch ${on ? "on" : ""}"></span><button class="icon-btn sm">${ic.more}</button></div>`;
const routines = () => `${topbar("Schedules", "", `<button class="btn primary sm">${ic.plus}New</button>`, "today")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="sec">${av(BOTS[0], 18)}<h2>Anchor</h2></div><div class="card" style="margin-bottom:24px">${rtRow("Morning briefing", "Weekdays at 8:00 AM · Next: tomorrow", "Ran today 8:00", true)}${rtRow("Inbox check", "Every day at 9:15 AM", "Ran today 9:15", true)}${rtRow("Deadline watch", "Every day at 9:00 AM · Paused", "Hasn't run yet", false)}</div>
  <div class="sec">${av(BOTS[2], 18)}<h2>Scout</h2></div><div class="card">${rtRow("Weekly market scan", "Mondays at 7:00 AM · Next: Mon", "Ran Nov 9", true)}</div></div></div></div>`;
const libRow = (icon, name, meta) => `<div class="row"><div class="thumb">${icon}</div><div class="grow"><div class="title">${name}</div><div class="sub">${meta}</div></div><div class="hover-acts"><button class="icon-btn" title="Open">${ic.open}</button><button class="icon-btn" title="Download">${ic.download}</button><button class="icon-btn" title="Go to the chat">${ic.chat}</button></div></div>`;
const gcard = (r) => { const b = bot(r.bot); return `<button class="gcard" data-act="ropen:${r.id}"><div class="pv">${art(r.art)}</div><div class="t ell">${r.title}</div><div class="m">${av(b, 16)}<span class="ell">${b.name}</span><span class="mono">${r.kind} · v${r.v}</span></div></button>`; };
const library = () => `${topbar("Library")}<div class="scroll"><div class="page"><div class="col enter" style="max-width:1000px">
  <div class="toolbar"><div class="search" style="flex:1;max-width:320px">${ic.search}Search everything your Bots made or keep</div><span class="spacer"></span><div class="seg" data-seg>${["Everything", "Made by Bots", "Files"].map((x, i) => `<button class="${i ? "" : "on"}">${x}</button>`).join("")}</div></div>
  ${sec("Made for you")}<div class="gallery" style="margin-bottom:28px">${R.slice(0, S.phone ? 4 : 3).map(gcard).join("")}</div>
  ${sec("Files")}<div class="card">${libRow(ic.file, "workshop-venues.pdf", "Scout · 214 KB · Today 9:12 AM")}${libRow(ic.file, "newsletter-draft.md", "Muse · 6 KB · Today 7:45 AM")}${libRow(ic.image, "lease-page-3.png", "You sent it to Do-it-all · 1.2 MB · Yesterday")}${libRow(ic.file, "march-invoices.xlsx", "Do-it-all · 48 KB · Nov 14")}</div></div></div></div>`;
const memRow = (t, pinned) => `<div class="row" style="min-height:44px"><div class="grow" style="font-size:13.5px;line-height:1.5">${t}</div>${pinned ? `<span style="color:var(--text-2);display:flex">${ic.pin}</span>` : ""}<div class="hover-acts"><button class="icon-btn sm" title="Edit">${ic.edit}</button><button class="icon-btn sm" title="Delete">${ic.trash}</button></div></div>`;
const memCard = (title, sub, rows) => `<div class="card" style="margin-bottom:12px"><div class="card-head">${title}<span class="sub">${sub}</span><span class="spacer"></span><button class="icon-btn sm" title="Add a line">${ic.plus}</button></div>${rows}</div>`;
const memory = () => `${topbar("What your Bots know", "", "", "today")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="toolbar"><div class="search" style="flex:1">${ic.search}Search past chats and memory</div></div>
  <div class="tabs" style="margin:0 0 16px;padding:0">${["Shared", "Anchor", "Do-it-all", "Scout", "Muse"].map((x, i) => `<button class="${i === 1 ? "on" : ""}">${x}</button>`).join("")}</div>
  ${memCard("Job", "What this Bot is for", memRow("Chief of staff and main Bot. Owns the morning briefing, inbox and calendar, and the waiting list."))}
  ${memCard("Rules", "How you want it to work", memRow("Draft things for approval. Never send, post, pay or delete on your own.", true) + memRow("Keep messages short and lead with what needs Rob."))}
  ${memCard("Work log", "Dated notes from recent work", memRow('<span class="chip mono" style="margin-right:8px">Nov 16</span>Lena prefers mornings for calls.'))}</div></div></div>`;
// ---------- Settings ----------
// One overview that reads like a health check, then eight real pages. Every control answers.
Object.assign(ic, {
  user: I('<circle cx="12" cy="8" r="3.5"/><path d="M5 20c.8-3.6 3.6-5.5 7-5.5s6.2 1.9 7 5.5"/>'),
  spark: I('<path d="M11 4l1.9 5.1L18 11l-5.1 1.9L11 18l-1.9-5.1L4 11l5.1-1.9z"/><path d="M18.5 16v4M16.5 18h4"/>'),
  coin: I('<circle cx="12" cy="12" r="8"/><path d="M14.6 9.6c-.5-.9-1.4-1.4-2.6-1.4-1.5 0-2.6.8-2.6 1.9 0 2.6 5.4 1.2 5.4 3.9 0 1.1-1.2 1.9-2.8 1.9-1.2 0-2.2-.5-2.7-1.4M12 6.7v1.5M12 15.9v1.4"/>'),
  shield: I('<path d="M12 3.5l7 2.6v5.4c0 4.3-2.9 7.6-7 9-4.1-1.4-7-4.7-7-9V6.1z"/><path d="M9 12l2.2 2.2 4-4.2"/>'),
  plug: I('<path d="M9 3.5v4M15 3.5v4M6.5 7.5h11V11a5.5 5.5 0 0 1-11 0zM12 16.5v4"/>'),
  bell: I('<path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2.2 2.2 0 0 0 4 0"/>'),
  lock: I('<rect x="5.5" y="10.5" width="13" height="9" rx="2"/><path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5"/>'),
});
const AIS = { Claude: ["Opus", "Sonnet", "Haiku"], ChatGPT: ["GPT-5", "GPT-5 mini"], Gemini: ["Pro", "Flash"] };
const EFFORTS = ["Low", "Medium", "High"];
Object.assign(S, {
  set: "overview", addKey: null,
  cfg: { lang: "English", quiet: true, limit: 180, warn80: true, atLimit: "Pause and ask me", jobCap: true, nBrowser: true, nSlack: true, nEmail: false, tDone: true, tFail: true, tSpend: true, tBrief: true,
    twoStep: true, nightly: true, keep: "14 days", screens: true, paused: false, slack: false, notion: false, openrouter: false, deepseek: false, phoneOut: false, backedUp: false, r1: true, r2: true },
  ai: { a: ["Claude", "Opus", "Medium"], d: ["ChatGPT", "GPT-5", "Medium"], s: ["Gemini", "Pro", "Low"], m: ["Claude", "Sonnet", "Medium"] },
  cap: { a: "No limit", d: "$40", s: "$20", m: "No limit" }, level: { gmail: "Read and draft", cal: "Read and change", drive: "Read and change", slack: "Read and draft", gh: "Read and change", notion: "Read only" },
  undone: {},
});
const SAY = {
  save: "Saved.", signout: "Signed out. Bots on this AI wait until you sign in again.", change: "Paste the new key. The old one stops working here.", add: "Added. Every Bot will read it.",
  rule: "Write it in plain words. You see how it reads before it is saved.", "try": "Type a command and see if it would be allowed, asked or blocked. Nothing runs.",
  pw: "Type your current password, then the new one twice.", backup: "Backing up now. This takes about a minute.", restore: "Pick a day. You will be asked twice before anything changes.",
  clean: "Cleaned up. 2.1 GB freed.", check: "You are up to date.", manage: "Choose which Bots may use this account.", login: "Logins come from your password manager. Add one there and it shows up here.",
};
const tog = (k) => `<button class="switch ${S.cfg[k] ? "on" : ""}" data-act="tog:${k}" role="switch" aria-checked="${!!S.cfg[k]}" aria-label="On or off"></button>`;
const pick = (k, opts) => `<div class="seg">${opts.map((o) => `<button class="${S.cfg[k] === o ? "on" : ""}" data-act="pick:${k}:${o}">${o}</button>`).join("")}</div>`;
const say = (label, id, cls = "") => `<button class="btn sm ${cls}" data-act="say:${id}">${label}</button>`;
const pickBtn = (text, act) => `<button class="sel" data-act="${act}">${text}${ic.chev}</button>`;
const srow = (title, sub = "", right = "", left = "") => `<div class="row srow">${left}<div class="grow"><div class="title">${title}</div>${sub ? `<div class="sub">${sub}</div>` : ""}</div>${right ? `<div class="acts">${right}</div>` : ""}</div>`;
const scard = (head, rows, sub = "") => `<div class="card scard">${head ? `<div class="card-head">${head}${sub ? `<span class="sub">${sub}</span>` : ""}</div>` : ""}${rows}</div>`;
const fine = (icon, text) => `<p class="fine">${icon}<span>${text}</span></p>`;
const tile = (t, on) => `<span class="tile ${on ? "on" : ""}">${t}</span>`;
const okChip = `<span class="chip ok">Connected</span>`;
const names = (ids) => { const n = ids.map((i) => bot(i).name); return n.length > 1 ? `${n.slice(0, -1).join(", ")} and ${n[n.length - 1]}` : n[0] || "no Bot yet"; };
const usedBy = (ai) => names(Object.keys(S.ai).filter((k) => S.ai[k][0] === ai));
const spent = 41.2;
const TAUGHT = () => [S.taught ? ["t0", "Anchor answers calendar invites without asking", "Taught today from a card"] : null, ["t1", "Do-it-all saves scanned receipts to Drive", "Taught Nov 12 from a card"], ["t2", "Muse creates draft documents", "Taught Nov 9 from a card"]].filter((t) => t && !S.undone[t[0]]);
const ALWAYS = ["Sending emails and messages", "Posting in public", "Paying for anything", "Going live: publishing and deploys"];

const SETS = [
  ["you", "You", ic.user, () => `Rob · Mexico City time · ${S.cfg.quiet ? "quiet 10 PM to 7:30 AM" : "no quiet hours"}`],
  ["ai", "AI accounts", ic.spark, () => `${["Claude", "ChatGPT", "Gemini"].concat(S.cfg.openrouter ? ["OpenRouter"] : [], S.cfg.deepseek ? ["DeepSeek"] : []).join(", ").replace(/, ([^,]*)$/, " and $1")} connected`],
  ["spend", "Spending", ic.coin, () => `$${spent.toFixed(0)} of $${S.cfg.limit} this month`],
  ["may", "What Bots may do", ic.check, () => { const n = TAUGHT().length; return `${n} ${n === 1 ? "thing" : "things"} taught · ${ALWAYS.length} always ask`; }],
  ["accounts", "Connected accounts", ic.plug, () => (S.cfg.slack ? `${S.cfg.notion ? 6 : 5} connected` : "Slack needs you to sign in again"), () => !S.cfg.slack],
  ["notify", "Notifications", ic.bell, () => `${[S.cfg.nBrowser && "Browser", S.cfg.nSlack && "Slack", S.cfg.nEmail && "Email"].filter(Boolean).join(" and ") || "Off"}${S.cfg.quiet ? " · quiet at night" : ""}`],
  ["safe", "Security and backups", ic.shield, () => (S.cfg.paused ? "All Bots are paused" : `${S.cfg.twoStep ? "Two-step sign-in on" : "Two-step sign-in off"} · backed up ${S.cfg.backedUp ? "just now" : "today 3:00 AM"}`), () => S.cfg.paused],
  ["computer", "Computer", ic.monitor, () => "78 GB free · up to date"],
];
const setOverview = () => `<h2 class="s-title">Settings</h2><p class="s-lead">Everything you can set, in one place. Each line shows how it is set right now. Amber means it needs you.</p>
  <div class="card scard">${SETS.map(([id, name, icon, now, needs]) => `<button class="row orow ${needs && needs() ? "needs" : ""}" data-act="set:${id}"><span class="ico">${icon}</span><span class="name">${name}</span><span class="now">${now()}</span>${ic.right}</button>`).join("")}</div>
  ${fine(ic.search, "Looking for one setting? Press Ctrl K and type it.")}`;

const setYou = () => `<h2 class="s-title">You</h2><p class="s-lead">Who your Bots work for, and when they stay quiet.</p>
  ${scard("About you", srow("Your name", "", `<span class="input val">Rob</span>`) + srow("Time zone", "Every time you see is in this zone.", pickBtn("Mexico City", "say:save")) + srow("Language", "What your Bots write to you in.", pick("lang", ["English", "Español"])))}
  ${scard("Quiet hours", srow("Hold messages at night", "From 10:00 PM to 7:30 AM. Urgent things still come through.", tog("quiet")))}
  ${sec("What every Bot knows about you", `<button class="more" data-act="say:add">${ic.plus}Add</button>`)}
  ${scard("", srow("Explain things plainly. One question at a time, with a recommendation.") + srow("Never send, post, pay or delete without my OK.") + srow("Times are in Mexico City time."))}`;

const keyRow = (id, name, mark, what) => {
  if (S.cfg[id]) return srow(name, `Key saved · pay per use · used by ${usedBy(name)}`, okChip + `<button class="btn ghost sm" data-act="tog:${id}">Remove</button>`, tile(mark, 1));
  if (S.addKey === id) return `<div class="row srow keyrow">${tile(mark)}<input class="input" id="key-in" type="password" placeholder="Paste the ${name} key here" aria-label="${name} key"><button class="btn sm primary" data-act="key:save:${id}">Save</button><button class="btn ghost sm" data-act="key:cancel">Cancel</button></div>`;
  return srow(name, what, `<button class="btn sm" data-act="key:add:${id}">Add a key</button>`, tile(mark));
};
const setAI = () => `<h2 class="s-title">AI accounts</h2><p class="s-lead">The AI services your Bots think with. Sign in with a subscription you already pay for, or add a key and pay for what you use.</p>
  ${scard("", srow("Claude", `Subscription · no extra cost per job · used by ${usedBy("Claude")}`, okChip + say("Sign out", "signout", "ghost"), tile("C", 1))
    + srow("ChatGPT", `Subscription · no extra cost per job · used by ${usedBy("ChatGPT")}`, okChip + say("Sign out", "signout", "ghost"), tile("G", 1))
    + srow("Gemini", `Key ending 4f2a · pay per use · $3.10 this month · used by ${usedBy("Gemini")}`, okChip + say("Change", "change", "ghost"), tile("Ge", 1))
    + keyRow("openrouter", "OpenRouter", "O", "One key for many AIs. Pay per use.") + keyRow("deepseek", "DeepSeek", "D", "A low-cost AI. Pay per use."))}
  ${fine(ic.lock, "Keys are locked away on your own server. They are never shown again, and your Bots never see them.")}
  ${sec("Which AI each Bot uses")}
  ${scard("", BOTS.map((b) => { const [ai, model, eff] = S.ai[b.id]; return `<div class="row srow">${av(b, 24)}<div class="grow"><div class="title">${b.name}</div><div class="sub">${b.title}</div></div><div class="sels">${pickBtn(ai, `cyc:${b.id}:0`)}${pickBtn(model, `cyc:${b.id}:1`)}${pickBtn(eff, `cyc:${b.id}:2`)}</div></div>`; }).join(""))}
  ${fine(ic.info, "Moving a Bot to another AI starts a fresh conversation. What it knows stays.")}`;

const capBar = (v, of, c) => `<span class="meter wide"><i style="width:${Math.min(100, (v / of) * 100)}%;${c ? `background:${c}` : ""}"></i></span>`;
const setSpend = () => { const pct = Math.round((spent / S.cfg.limit) * 100); return `<h2 class="s-title">Spending</h2><p class="s-lead">What pay-per-use AI has cost this month, and where it stops. Subscriptions are not counted here.</p>
  <div class="card scard spendbox"><div class="big"><b class="mono">$${spent.toFixed(2)}</b><span>of $${S.cfg.limit} this month</span><span class="spacer"></span><span class="pct mono">${pct}%</span></div>${capBar(spent, S.cfg.limit)}<div class="sub">On pace for about $62 by the end of the month.</div></div>
  ${scard("Limits", srow("Monthly limit", "All Bots together.", `<span class="stepper"><button class="icon-btn sm" data-act="step:-20" aria-label="Lower">−</button><b>$${S.cfg.limit}</b><button class="icon-btn sm" data-act="step:20" aria-label="Raise">+</button></span>`)
    + srow("Tell me at 80%", "One message, once a month.", tog("warn80")) + srow("At the limit", "", pick("atLimit", ["Pause and ask me", "Only warn me"]))
    + srow("One job can't run away", "A single job stops at $5 and asks you.", tog("jobCap")))}
  ${sec("By Bot")}
  ${scard("", [["a", 22.4], ["s", 11.3], ["d", 5.1], ["m", 2.4]].map(([id, v]) => { const b = bot(id); return `<div class="row srow">${av(b, 24)}<div class="grow"><div class="title">${b.name}</div></div>${capBar(v, 24, b.color)}<div class="acts"><span class="mono amt">$${v.toFixed(2)}</span>${pickBtn(S.cap[id], `cap:${id}`)}</div></div>`; }).join(""))}`; };

const setMay = () => { const t = TAUGHT(); return `<h2 class="s-title">What Bots may do</h2><p class="s-lead">You teach your Bots by answering. When you say "stop asking" on a card, it lands here in plain words. Undo any line.</p>
  ${sec("You taught them")}
  ${scard("", t.length ? t.map(([id, a, b]) => srow(a, b, `<button class="btn ghost sm" data-act="undo:${id}">Undo</button>`)).join("") : srow("Nothing yet.", "Approve something on Today and you will be asked if it is always OK."))}
  ${scard(`${ic.lock}Always asks you first`, `<ul class="bullets">${ALWAYS.map((x) => `<li>${x}</li>`).join("")}</ul>`, "Nothing can switch these off")}
  ${sec("Your own rules", `<button class="more" data-act="say:rule">${ic.plus}New rule</button>`)}
  ${scard("", srow("Scout may send data to example.org without asking", "Used 12 times", `<span class="chip ok">Allow</span>` + tog("r1")) + srow("Do-it-all asks before it deletes anything", "Used 3 times", `<span class="chip">Ask</span>` + tog("r2"))
    + `<button class="row srow link" data-act="say:try"><div class="grow"><div class="title">Try a command</div><div class="sub">See what would happen, without running anything.</div></div>${ic.right}</button>`)}`; };

const acct = (id, name, mark, who, bots) => srow(name, `${who} · ${names(bots)}`, pickBtn(S.level[id], `lvl:${id}`) + say("Bots", "manage", "ghost"), tile(mark, 1));
const setAccounts = () => `<h2 class="s-title">Connected accounts</h2><p class="s-lead">Sign in once. Choose which Bots may use each account and how far they can go. Sending and deleting always ask you first.</p>
  ${scard("", acct("gmail", "Gmail", "M", "you@example.com", ["a", "m"]) + acct("cal", "Calendar", "31", "you@example.com", ["a"]) + acct("drive", "Drive", "Dr", "you@example.com", ["d", "m"])
    + (S.cfg.slack ? acct("slack", "Slack", "S", "Your workspace", ["a"]) : srow("Slack", `<span class="warn">The sign-in ran out. Anchor can't message you there.</span>`, `<button class="btn sm signal" data-act="recon:slack">Sign in again</button>`, tile("S")))
    + acct("gh", "GitHub", "Gh", "Your account", ["d"])
    + (S.cfg.notion ? acct("notion", "Notion", "N", "Your workspace", ["a"]) : srow("Notion", "Not connected", `<button class="btn sm" data-act="recon:notion">Connect</button>`, tile("N"))))}
  ${sec("Saved logins", `<button class="more" data-act="say:login">${ic.plus}Add</button>`)}
  ${scard("", srow("Domain registrar", "Used by Do-it-all · last used today", "", `<span class="tile">${ic.keys}</span>`) + srow("Bank portal", "Used by Do-it-all", `<span class="chip">Asks every time</span>`, `<span class="tile">${ic.keys}</span>`))}
  ${fine(ic.lock, "Logins come from your password manager when a Bot needs one. Passwords are never shown here.")}`;

const setNotify = () => `<h2 class="s-title">Notifications</h2><p class="s-lead">How your Bots reach you, and about what.</p>
  ${scard("Where", srow("In the browser", "On this computer.", tog("nBrowser")) + srow("Slack message", "From Anchor, in your own channel.", tog("nSlack")) + srow("Email summary", "One email each evening.", tog("nEmail")))}
  ${scard("Tell me when", srow("A Bot needs me", "Always on. This is what Today is for.", `<span class="chip">${ic.lock}Always</span>`) + srow("A job is finished", "", tog("tDone")) + srow("Something failed", "", tog("tFail")) + srow("Spending passes 80%", "", tog("tSpend")) + srow("Morning briefing", "Every day at 7:30 AM.", tog("tBrief")))}
  ${fine(ic.moon, `During quiet hours only urgent things come through. <button class="lnk" data-act="set:you">Change quiet hours</button>`)}`;

const setSafe = () => `<h2 class="s-title">Security and backups</h2><p class="s-lead">Who can get in, how to stop everything, and how to get it all back.</p>
  ${scard("Signing in", srow("Password", "Changed 3 weeks ago.", say("Change", "pw")) + srow("Second step", "A code from your phone when you sign in on a new device.", tog("twoStep")))}
  ${scard("Where you're signed in", srow("This computer · Chrome", "Active now", `<span class="chip">This one</span>`) + (S.cfg.phoneOut ? "" : srow("Phone · Safari", "2 hours ago", `<button class="btn ghost sm" data-act="out">Sign out</button>`)))}
  <div class="card scard ${S.cfg.paused ? "halt" : ""}">${srow(S.cfg.paused ? "All Bots are paused" : "Stop everything", S.cfg.paused ? "Nothing runs until you resume. Nothing was lost." : "Every Bot stops where it is. Nothing is lost, and nothing runs until you resume.", `<button class="btn sm ${S.cfg.paused ? "signal" : ""}" data-act="pause">${S.cfg.paused ? "Resume all Bots" : "Pause all Bots"}</button>`)}</div>
  ${sec("Backups")}
  ${scard("", srow(`Last backup ${S.cfg.backedUp ? "just now" : "today at 3:00 AM"}`, "214 MB · chats, memory, files and settings.", `<button class="btn sm" data-act="bk">Back up now</button>`, `<span class="okdot">${ic.check}</span>`)
    + srow("Back up every night", "At 3:00 AM, and before every update.", tog("nightly")) + srow("Keep backups for", "", pick("keep", ["7 days", "14 days", "30 days"])) + srow("Go back to an earlier day", "You are asked twice before anything changes.", say("Choose a day", "restore")))}
  ${fine(ic.lock, "Keys and passwords are locked away. They are never shown, and never put in chats.")}`;

const setComputer = () => `<h2 class="s-title">Computer</h2><p class="s-lead">The machine your Bots live on.</p>
  ${scard("", `<div class="row srow"><div class="grow"><div class="title">Disk</div><div class="sub">78 GB free of 160 GB</div></div>${capBar(82, 160)}<div class="acts">${say("Clean up", "clean")}</div></div>`
    + srow("The Bots' screens", "Lets you watch a Bot work and take control.", tog("screens")) + srow("MegaBots is up to date", "Updates install only with your OK, after a backup.", say("Check", "check")))}`;

const SET_PAGES = { overview: setOverview, you: setYou, ai: setAI, spend: setSpend, may: setMay, accounts: setAccounts, notify: setNotify, safe: setSafe, computer: setComputer };
const prefs = () => {
  const cur = SET_PAGES[S.set] ? S.set : "overview", name = (SETS.find((x) => x[0] === cur) || [0, "Settings"])[1];
  const head = S.phone && cur !== "overview" ? `<header class="topbar back"><button class="icon-btn" data-act="set:overview" aria-label="Back">${ic.back}</button><h1>${name}</h1></header>` : topbar("Settings", "", "", S.phone ? "today" : "");
  const nav = S.phone ? "" : `<nav class="snav"><button class="${cur === "overview" ? "on" : ""}" data-act="set:overview">${ic.grid}Overview</button><i class="rule"></i>${SETS.map(([id, n, icon, , needs]) => `<button class="${cur === id ? "on" : ""}" data-act="set:${id}">${icon}${n}${needs && needs() ? `<i class="dot"></i>` : ""}</button>`).join("")}</nav>`;
  return `${head}<div class="scroll"><div class="page"><div class="settings">${nav}<div class="sbody enter">${SET_PAGES[cur]()}</div></div></div></div>`;
};

// ---------- Command bar ----------
function palRows(q) {
  const raw = q.trim();
  q = raw.toLowerCase();
  const groups = [
    ["Needs you", openItems().map((id) => [av(bot(W[id].bot), 18), W[id].title, W[id].kind, `sel:${id}`])],
    ["Bots", BOTS.map((b) => [av(b, 18), b.name, b.title, `go:bot:${b.id}`])],
    ["Rooms", [[stack(["a", "s", "m"], 16), ROOM.name, "Anchor leads · 4 Bots", "go:room"]]],
    ["Places", [[ic.home, "Today", "", "go:today"], [ic.folder, "Library", "Everything your Bots made or keep", "go:library"], [ic.pulse, "Everything that happened", "", "go:activity"], [ic.repeat, "Schedules", "What runs on its own", "go:routines"], [ic.book, "What your Bots know", "", "go:memory"], [ic.gear, "Settings", "", "go:prefs"]]],
    ["Do", [[ic.plus, "New Bot", "", "newbot"], [ic.plus, "New room", "A goal several Bots work on together", "newroom"]]],
  ];
  const KEYS = { you: "name, time zone, language, quiet hours", ai: "keys, models, Claude, ChatGPT, Gemini", spend: "budget, limits, cost", may: "rules, taught, approvals", accounts: "Gmail, Calendar, Drive, Slack, logins", notify: "alerts, briefing", safe: "password, pause all Bots, restore", computer: "disk, screens, updates" };
  if (raw) groups.splice(4, 0, ["Settings", SETS.map(([id, n, icon]) => [icon, n, KEYS[id], `set:${id}`])]);
  const any = raw && groups.some(([, rows]) => rows.some((r) => (r[1] + " " + r[2]).toLowerCase().includes(q)));
  const tellLast = any && raw.split(/\s+/).length < 3; // a short word that matches something opens it; it never starts a run by accident
  let first = !raw || tellLast;
  const tell = raw ? `<button class="pal-row ${tellLast ? "" : "on"}" data-act="tell">${av(BOTS[0], 18)}<span class="grow ell">Tell Anchor: “${raw.replace(/</g, "&lt;")}”<small>Anchor picks who does it</small></span>${tellLast ? "" : "<kbd>Enter</kbd>"}</button>` : "";
  const list = groups.map(([name, rows]) => {
    const hit = rows.filter((r) => !q || (r[1] + " " + r[2]).toLowerCase().includes(q));
    if (!hit.length) return "";
    return `<div class="eyebrow">${name}</div>${hit.map(([icon, t, s2, act]) => { const on = first; first = false; return `<button class="pal-row ${on ? "on" : ""}" data-act="${act}">${icon}<span class="grow ell">${t}${s2 ? `<small>${s2}</small>` : ""}</span>${on ? "<kbd>Enter</kbd>" : ""}</button>`; }).join("")}`;
  }).join("");
  return tellLast ? list + tell : tell + list;
}
const palette = () => `<div class="backdrop" data-act="pal-close"><div class="palette" data-stop role="dialog" aria-label="Ask or search">
  <div class="pal-in">${ic.search}<input id="pal-input" placeholder="Ask for anything, or search" autocomplete="off" aria-label="Search or ask"><kbd>Esc</kbd></div>
  <div class="pal-list" id="pal-list">${palRows("")}</div><div class="pal-foot"><span><kbd>↑</kbd><kbd>↓</kbd>move</span><span><kbd>Enter</kbd>open or send</span><span class="spacer" style="flex:1"></span><span>Start with a Bot's name to talk to that Bot</span></div></div></div>`;
const newBot = () => {
  const b = { color: "#4fb5a5", shape: "pebble" }, COLORS = ["#f5f5f5", "#e5484d", "#e8702e", "#4cc06a", "#4fb5a5", "#3b82f6", "#8b5cf6", "#e64a9c", "#7a7a7a"];
  return `<div class="backdrop" data-act="pal-close" style="align-items:center;padding:16px"><div class="palette" data-stop style="width:720px" role="dialog" aria-label="New Bot">
    <div class="side-head" style="height:52px"><div class="t"><span class="n">New Bot</span></div><button class="icon-btn" data-act="pal-close" title="Close">${ic.x}</button></div>
    <div class="nb"><div class="nb-look">${av(b, 88)}<div class="nb-shapes">${Object.keys(SHAPES).map((s) => `<button class="${s === b.shape ? "on" : ""}" aria-label="${s}">${av({ color: b.color, shape: s }, 28)}</button>`).join("")}</div><div class="nb-colors">${COLORS.map((c) => `<button class="${c === b.color ? "on" : ""}" style="background:${c}" aria-label="Colour"></button>`).join("")}</div></div>
      <div style="display:flex;flex-direction:column;gap:14px;min-width:0"><div class="field"><label>Name</label><div class="input">Atlas</div></div><div class="field"><label>Job, in one line</label><div class="input">Travel and logistics</div></div><div class="field"><label>Soul</label><div class="input" style="height:76px;align-items:flex-start;padding-top:8px">Organized and calm. Books nothing without a yes.</div><span class="hint">Personality and focus. You can change it later.</span></div></div></div>
    <div class="actbar"><button class="btn ghost">${ic.bolt}Let Anchor draft it</button><span class="spacer"></span><button class="btn" data-act="pal-close">Cancel</button><button class="btn primary" data-act="pal-close">Create Bot</button></div></div></div>`;
};

// ---------- Shells ----------
const PAGES = { today, room, "review-item": reviewItem, activity, routines, library, memory, prefs };
const isBot = () => S.route.startsWith("bot:");
function deskApp() {
  const b = isBot() ? bot(S.route.slice(4)) : null, scr = b && S.panel === "screen";
  const side = b ? (scr ? screen(b) : S.panel === "details" ? details(b) : "") : "";
  return `<div class="app">${sidebar(scr)}<main class="sheet ${scr ? "narrow" : ""}">${b ? chat(b) : PAGES[S.route]()}</main>${side}</div>`;
}
const TABS = [["today", "Today", ic.home], ["bots", "Bots", ic.bots], ["library", "Library", ic.folder]];
const tabbar = () => `<nav class="tabbar">${TABS.map(([id, t, icon]) => `<button class="${isOn(id) ? "on" : ""}" data-go="${id}">${icon}${t}${navCount(id)}</button>`).join("")}</nav>`;
function phoneApp() {
  const r = S.route, b = isBot() ? bot(r.slice(4)) : null;
  if (b) return `<div class="app">${S.panel === "screen" ? screen(b) : S.panel === "details" ? details(b) : `<main class="sheet">${chat(b)}</main>`}</div>`;
  let page;
  if (r === "bots") page = `${topbar("Bots", "", `<button class="icon-btn" data-act="palette" aria-label="Search">${ic.search}</button><button class="icon-btn" data-act="newbot" aria-label="New Bot">${ic.plus}</button>`)}<div class="scroll list enter">${BOTS.map((x) => botRow(x, 40)).join("")}<div class="sb-label"><span class="eyebrow">Rooms</span></div>${roomRow()}${quietRoom("YouTube channel", ["m", "s"])}${quietRoom("Personal website", ["d", "m"])}</div>`;
  else page = PAGES[r]();
  const tabs = ["today", "bots", "library"].includes(r);
  return `<div class="app"><main class="sheet">${page}</main>${tabs ? tabbar() : ""}</div>`;
}
const root = document.getElementById("root");
function render() {
  document.body.classList.toggle("phone", S.phone);
  root.innerHTML = (S.phone ? phoneApp() : deskApp()) + (S.palette ? palette() : "") + (S.newbot ? newBot() : "");
  if (S.palette) { const i = document.getElementById("pal-input"); i.focus(); i.oninput = () => (document.getElementById("pal-list").innerHTML = palRows(i.value)); }
  const cs = root.querySelector(".chat-scroll"); if (cs) cs.scrollTop = cs.scrollHeight;
}
function toast(t) { document.querySelectorAll(".toast").forEach((x) => x.remove()); const d = document.createElement("div"); d.className = "toast"; d.setAttribute("role", "status"); d.innerHTML = ic.check + t; document.body.appendChild(d); setTimeout(() => d.remove(), 2700); }
function go(route, open) {
  if (route === "prefs" && S.route !== "prefs") { S.set = "overview"; S.addKey = null; }
  S.route = route; S.control = false; S.big = false; S.palette = false; S.newbot = false;
  S.panel = open || null;
  render();
}
function resolve(id, how) {
  S.res[id] = how;
  S.teach = W[id].teach && how === "approved" ? id : null;
  document.querySelectorAll(`[data-w="${id}"]`).forEach((el) => { const r = el.querySelector(".receipt"); if (r) r.innerHTML = receiptHtml(id, how); el.classList.add("done"); if (how === "denied") el.classList.add("denied"); if (el.classList.contains("next")) { el.style.transition = "opacity .25s, transform .25s"; el.style.opacity = "0"; el.style.transform = "translateX(-14px)"; } });
  toast({ "w1:approved": "Approved. Anchor accepted the invite.", "w1:denied": "Denied. Anchor declined it.", "w2:done": "Handed back. Do-it-all carried on.", "w3:picked": "Got it. Scout is booking a visit.", "w4:approved": "Approved. Muse marked it final.", "w4:changes": "Sent back to Muse." }[`${id}:${how}`]);
  setTimeout(() => { if (S.route === "today" || S.route === "room" || id === "w2") render(); else { const b = S.route.startsWith("bot:"); if (b) render(); else refreshChrome(); } }, id === "w2" ? 250 : 420);
}
function refreshChrome() { const sb = root.querySelector(".sidebar"); if (sb) sb.outerHTML = sidebar(sb.classList.contains("rail")); const tb = root.querySelector(".tabbar"); if (tb) tb.outerHTML = tabbar(); }

document.addEventListener("click", (e) => {
  const seg = e.target.closest("[data-seg] button");
  if (seg) { seg.parentElement.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === seg)); return; }
  const g = e.target.closest("[data-go]");
  const a = e.target.closest("[data-act]");
  if (a && (!g || a.contains(g) === false || a === g)) {
    const [act, p1, p2] = a.dataset.act.split(":");
    if (act === "pal-close") { if (e.target.closest("[data-stop]") && !e.target.closest("button[data-act='pal-close']")) return; S.palette = false; S.newbot = false; return render(); }
    if (act === "palette") { S.palette = true; return render(); }
    if (act === "newbot") { S.palette = false; S.newbot = true; return render(); }
    if (act === "go") return go(p2 ? `${p1}:${p2}` : p1);
    if (act === "screen") { S.panel = S.panel === "screen" ? null : "screen"; S.control = false; S.big = false; return render(); }
    if (act === "details") { S.panel = S.panel === "details" ? null : "details"; return render(); }
    if (act === "dtab") { S.dtab = p1; return render(); }
    if (act === "close-panel") { S.panel = null; S.control = false; S.big = false; return render(); }
    if (act === "big") { S.big = !S.big; document.getElementById("screen").classList.toggle("big", S.big); return; }
    if (act === "take") { S.control = true; const el = document.getElementById("screen"); el.classList.add("mine"); document.getElementById("ctl").dataset.up = "0"; return; }
    if (act === "give") { S.control = false; const el = document.getElementById("screen"); el.classList.remove("mine"); if (S.route === "bot:d" && !S.res.w2) return resolve("w2", "done"); return toast("Handed back. The Bot is taking a fresh look."); }
    if (act === "type") { if (!S.control || S.route !== "bot:d" || S.typed) return; S.typed = true; [..."481207"].forEach((d, i) => setTimeout(() => { const box = document.querySelectorAll("#screen .boxes i")[i]; if (box) { box.textContent = d; box.classList.remove("f"); } }, 160 * i)); return; }
    if (act === "hands") { S.palette = false; S.route = "bot:d"; S.panel = "screen"; S.control = true; S.big = false; return render(); }
    if (act === "res") return resolve(p1, p2);
    if (act === "sel") { S.palette = false; S.sel = p1; if (S.route !== "today") { S.route = "today"; S.panel = null; } return render(); }
    if (act === "newroom") { S.palette = false; render(); return toast("Ask for something big and Anchor opens a room for it."); }
    if (act === "otherroom") return toast("A made-up room. Open Workshop launch to see how a room works.");
    if (act === "tellroom") return toast("Sent. Anchor reads it and passes on only what each Bot needs.");
    if (act === "reopen") return toast("Reopened. Anchor will ask you before it goes ahead.");
    if (act === "notes") { S.notes = !S.notes; return render(); }
    if (act === "deck") { const open = openItems(), i = open.indexOf(S.sel); S.sel = open[(i + +p1 + open.length) % open.length]; return render(); }
    if (act === "teach") { const yes = p1 === "yes"; if (yes) S.taught = true; S.teach = null; toast(yes ? "Got it. Anchor won't ask about this again." : "OK. Anchor keeps asking."); return render(); }
    if (act === "tell") { S.palette = false; toast("Sent to Anchor. It will pick who does it."); return go("bot:a"); }
    if (act === "ropen") { S.rsel = p1; S.rdev = "desktop"; S.back = S.route === "today" ? "today" : "library"; return go("review-item"); }
    if (act === "rdev") { S.rdev = p1; return render(); }
    if (act === "set") { S.palette = false; S.set = p1; S.addKey = null; S.route = "prefs"; S.panel = null; render(); const sc = root.querySelector(".scroll"); if (sc) sc.scrollTop = 0; return; }
    if (act === "tog") { S.cfg[p1] = !S.cfg[p1]; return render(); }
    if (act === "pick") { S.cfg[p1] = p2; return render(); }
    if (act === "say") return toast(SAY[p1] || "Done.");
    if (act === "step") { S.cfg.limit = Math.max(20, Math.min(500, S.cfg.limit + +p1)); return render(); }
    if (act === "cyc") { const row = S.ai[p1], i = +p2; if (i === 0) { const ks = Object.keys(AIS); row[0] = ks[(ks.indexOf(row[0]) + 1) % ks.length]; row[1] = AIS[row[0]][0]; toast(`${bot(p1).name} now thinks with ${row[0]}. It starts a fresh conversation.`); } else if (i === 1) { const ms = AIS[row[0]]; row[1] = ms[(ms.indexOf(row[1]) + 1) % ms.length]; } else row[2] = EFFORTS[(EFFORTS.indexOf(row[2]) + 1) % 3]; return render(); }
    if (act === "cap") { const o = ["No limit", "$20", "$40", "$80"]; S.cap[p1] = o[(o.indexOf(S.cap[p1]) + 1) % o.length]; return render(); }
    if (act === "lvl") { const o = ["Read only", "Read and draft", "Read and change"]; S.level[p1] = o[(o.indexOf(S.level[p1]) + 1) % o.length]; return render(); }
    if (act === "undo") { S.undone[p1] = true; render(); return toast("Undone. It will ask you again."); }
    if (act === "key") { if (p1 === "add") { S.addKey = p2; render(); const k = document.getElementById("key-in"); if (k) k.focus(); return; } if (p1 === "save") { S.cfg[p2] = true; S.addKey = null; render(); return toast("Saved and locked away. It won't be shown again."); } S.addKey = null; return render(); }
    if (act === "recon") { S.cfg[p1] = true; render(); return toast(p1 === "slack" ? "Signed in. Anchor can reach you on Slack again." : "Connected. Choose which Bots may use it."); }
    if (act === "pause") { S.cfg.paused = !S.cfg.paused; render(); return toast(S.cfg.paused ? "All Bots are paused." : "Resumed. Your Bots carry on where they stopped."); }
    if (act === "out") { S.cfg.phoneOut = true; render(); return toast("Signed out on that phone."); }
    if (act === "bk") { S.cfg.backedUp = true; render(); return toast("Backed up just now."); }
    if (act === "rres") { S.rdone[S.rsel] = p1; if (S.rsel === "r2" && !S.res.w4) { S.res.w4 = p1; } toast(p1 === "approved" ? "Approved." : "Sent back with your notes."); return render(); }
    return;
  }
  if (g) go(g.dataset.go, g.dataset.open);
});
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); S.palette = !S.palette; return render(); }
  if (e.key === "Escape") { if (S.palette || S.newbot) { S.palette = false; S.newbot = false; return render(); } if (S.big) { S.big = false; return render(); } }
  if (S.palette) { if (e.key === "Enter") { const r = root.querySelector(".pal-row.on"); if (r) r.click(); } return; }
  if (S.route === "today" && !e.ctrlKey && !e.metaKey && !S.panel) {
    const k = e.key.toLowerCase(), open = openItems(), i = open.indexOf(S.sel);
    if ((k === "j" || k === "arrowright") && open.length > 1) { S.sel = open[(i + 1) % open.length]; render(); }
    if ((k === "k" || k === "arrowleft") && open.length > 1) { S.sel = open[(i - 1 + open.length) % open.length]; render(); }
    if ((S.sel === "w1" || S.sel === "w4") && k === "a") resolve(S.sel, "approved");
    if (S.sel === "w1" && k === "d") resolve("w1", "denied");
    if (S.sel === "w3" && (k === "1" || k === "2")) resolve("w3", "picked");
  }
});

// Clocks, countdowns and the live step trail
let tick = 0;
setInterval(() => {
  tick++;
  document.querySelectorAll("[data-up]").forEach((el) => { const v = +el.dataset.up + 1; el.dataset.up = v; el.textContent = fmt(v); });
  document.querySelectorAll("[data-down]").forEach((el) => { const v = Math.max(0, +el.dataset.down - 1); el.dataset.down = v; el.textContent = fmt(v) + " left"; });
  if (tick % 6 === 0 && S.step < 4) {
    S.step++;
    document.querySelectorAll('[data-steps="a"]').forEach((el) => (el.innerHTML = stepsHtml(BOTS[0], +el.dataset.max || 99)));
    document.querySelectorAll('[data-now="a"]').forEach((el) => (el.textContent = previewOf(BOTS[0])));
  }
}, 1000);

// Start: phone layout on narrow screens; ?s=<preset> jumps to a state for still pictures
const q = new URLSearchParams(location.search);
const ALL = { w1: "approved", w2: "done", w3: "picked", w4: "approved" };
const PRESETS = {
  today: {}, "today-hands": { sel: "w2" }, "today-review": { sel: "w4" }, "today-choice": { sel: "w3" }, "today-teach": { res: { w1: "approved" }, teach: "w1" },
  "today-clear": { res: ALL }, box: { palette: true }, chat: { route: "bot:a", res: { w1: "approved" } }, "chat-ask": { route: "bot:a" }, about: { route: "bot:a", panel: "details", res: { w1: "approved" } },
  "chat-screen": { route: "bot:a", panel: "screen", res: { w1: "approved" } }, hands: { route: "bot:d", panel: "screen" }, "hands-control": { route: "bot:d", panel: "screen", control: true, typed: true },
  library: { route: "library" }, "review-item": { route: "review-item" }, activity: { route: "activity" }, routines: { route: "routines" }, memory: { route: "memory" }, rules: { route: "prefs", set: "may", taught: true }, settings: { route: "prefs" },
  "set-you": { route: "prefs", set: "you" }, "set-ai": { route: "prefs", set: "ai" }, "set-spend": { route: "prefs", set: "spend" }, "set-accounts": { route: "prefs", set: "accounts" }, "set-notify": { route: "prefs", set: "notify" }, "set-safe": { route: "prefs", set: "safe" }, "set-computer": { route: "prefs", set: "computer" },
  bots: { route: "bots" }, "new-bot": { newbot: true }, room: { route: "room" }, "room-notes": { route: "room", notes: true }, "room-moving": { route: "room", res: { w3: "picked", w4: "approved" } },
  "today-busy": { sel: "w3" },
};
Object.assign(S, PRESETS[q.get("s")] || {});
const mq = window.matchMedia("(max-width: 760px)");
const setPhone = () => { S.phone = q.get("phone") ? true : mq.matches; render(); };
mq.addEventListener("change", setPhone);
setPhone();
