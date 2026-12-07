// MegaBots redesign, round 2: clickable prototype with made-up data. Not production code.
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
const W = {
  w1: { bot: "a", kind: "Approval", tag: "Email", title: "Send the reply to Lena about Thursday's interview", ago: "3 min", left: 1694,
    next: "If you approve, Anchor sends it right away and files the thread." },
  w2: { bot: "d", kind: "Needs your hands", tag: "Sign-in code", title: "Type the 6-digit code from your phone", ago: "2 min",
    next: "You type the code and hand back. Do-it-all finishes the lease renewal on its own." },
  w3: { bot: "s", kind: "Decision", tag: "2 options", title: "Choose the venue for the workshop", ago: "9 min",
    next: "Scout books a visit at the one you pick and puts it on your calendar." },
};
const STEPS = {
  a: ["Opened your calendar", "Found Thursday, Nov 19", "Checking for conflicts around 10:00 AM", "Reading the invite from Lena", "Comparing with your focus block"],
  s: ["Searched for venues in Roma Norte and Condesa", "Opened 14 sources", "Reading source 9 of 14", "Noting prices and seats", "Checking who is free on Dec 4"],
  d: ["Opened the lease portal", "Filled in the renewal form", "Stopped at a sign-in code"],
  m: ["Saved newsletter-draft.md", "Sent version 2 for your review"],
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
const S = { route: "home", panel: null, big: false, control: false, res: {}, sel: null, detail: false, typed: false, step: 2,
  rsel: "r1", rdev: "desktop", rdone: {}, dtab: "Overview", stab: "Approval rules", palette: false, newbot: false, phone: false };
const openItems = () => Object.keys(W).filter((id) => !S.res[id]);
const reviewOpen = () => R.filter((r) => r.status === "review" && !S.rdone[r.id]).length;
function stateOf(b) {
  if (b.id === "a") return "working";
  if (b.id === "d") return S.res.w2 ? "working" : "needs";
  if (b.id === "s") return "working";
  return "asleep";
}
function previewOf(b) {
  if (b.id === "a") return STEPS.a[Math.min(S.step, 4)];
  if (b.id === "d") return S.res.w2 ? "Submitting the lease renewal" : "Needs your hands for a sign-in code";
  if (b.id === "s") return S.res.w3 ? "Booking a visit at the venue" : "Reading source 9 of 14";
  return "Asleep. Newsletter is ready to review";
}
const timeOf = (b) => ({ a: "0:42", d: S.res.w2 ? "0:05" : "2m", s: "12m", m: "7:45" }[b.id]);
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
  const st = stateOf(b), off = st === "asleep";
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
function askContent(id, full) {
  if (id === "w1") return `<div class="mail"><div class="h"><span>To</span><b>Lena Ortiz</b><span>Subject</span><b>Re: Thursday interview</b></div>
      <div class="b"><p>Hi Lena, Thursday at 10:00 works. I'll join from Mexico City, so the video link is perfect.</p>${full === true ? "<p>Is there anything you'd like me to prepare? I can share two short case studies ahead of time.</p><p>Best,<br>Rob</p>" : ""}</div></div>
    <div class="why">${ic.info}Sending email always needs your OK.${full === "chat" ? "<button>Allow these for 30 min</button>" : ""}</div>`;
  if (id === "w2") return `<div class="hands-grid"><p class="d" style="margin:0">The lease portal sent a code to your phone. Do-it-all can't see it, so it stopped and kept the page open for you.</p><div class="shot">${desk(bot("d"), { thumb: true })}</div></div>${full === true ? "" : '<div style="height:12px"></div>'}`;
  return `<p class="d">Both are free on Dec 4 and under budget.</p><div class="opts">
      <button class="opt" data-act="res:w3:picked"><kbd>1</kbd><div><div class="t">Roma Norte studio</div><div class="s">40 seats · natural light · 10 min from the metro</div></div><span class="mono">$380</span></button>
      <button class="opt" data-act="res:w3:picked"><kbd>2</kbd><div><div class="t">Condesa terrace</div><div class="s">60 seats · outdoors · needs a rain plan</div></div><span class="mono">$450</span></button></div>`;
}
function askButtons(id, where) {
  if (id === "w1") return `<button class="btn primary" data-act="res:w1:approved">Approve<kbd>A</kbd></button><button class="btn" data-act="res:w1:denied">Deny<kbd>D</kbd></button><button class="btn ghost">Edit first</button>`;
  if (id === "w2") return `<button class="btn signal" data-act="hands">${ic.hand}Take control</button><button class="btn ghost">Later</button>`;
  return `<button class="btn ghost">Type your own</button>`;
}
function receiptHtml(id, how) {
  const t = { "w1:approved": "<b>You approved.</b> Anchor sent the reply to Lena.", "w1:denied": "<b>You said no.</b> Anchor dropped the reply.",
    "w2:done": "<b>You typed the code.</b> Do-it-all carried on.", "w3:picked": "<b>You chose the Roma Norte studio.</b> Scout is booking a visit." }[`${id}:${how}`];
  return `${how === "denied" ? ic.x : ic.check}<span>${t}</span><span class="mono">9:32 AM</span>`;
}
function ask(id) {
  const w = W[id], r = S.res[id];
  return `<div class="ask ${r ? "done" : ""} ${r === "denied" ? "denied" : ""}" data-w="${id}">
    <div class="ask-head"><span class="lbl"><i class="live-dot" style="--c:var(--signal)"></i>${w.kind}</span><span class="chip">${w.tag}</span><span class="spacer"></span>${w.left ? `<span class="left" data-down="${w.left}">${fmt(w.left)} left</span>` : ""}</div>
    <div class="ask-fold"><div><div class="ask-body"><h4>${w.title}</h4>${askContent(id, "chat")}<div class="btns">${askButtons(id)}</div></div></div></div>
    <div class="receipt">${r ? receiptHtml(id, r) : ""}</div></div>`;
}

// ---------- Sidebar ----------
const NAV = [["home", "Home", ic.home], ["waiting", "Waiting on you", ic.inbox], ["review", "Review", ic.review], ["activity", "Activity", ic.pulse]];
const LOW = [["routines", "Routines", ic.repeat], ["library", "Library", ic.folder], ["memory", "Memory", ic.book]];
const navCount = (id) => id === "waiting" ? `<i class="count signal ${openItems().length ? "" : "zero"}" style="font-style:normal">${openItems().length}</i>` : id === "review" ? `<i class="count ${reviewOpen() ? "" : "zero"}" style="font-style:normal">${reviewOpen()}</i>` : "";
const isOn = (id) => S.route === id || (id === "review" && S.route === "review-item") || (id === "home" && S.route === "screens");
const navItem = ([id, t, icon]) => `<button class="nav-item ${isOn(id) ? "active" : ""}" data-go="${id}" title="${t}">${icon}<span>${t}</span>${navCount(id)}</button>`;
function botRow(b, size = 28) {
  const st = stateOf(b);
  return `<button class="bot-row ${S.route === "bot:" + b.id ? "active" : ""}" data-go="bot:${b.id}" style="--c:${b.color}" title="${b.name}">${avp(b, size)}
    <div class="meta"><div class="name">${b.name}${b.primary ? star : ""}</div><div class="preview ${st}">${previewOf(b)}</div></div><span class="t">${timeOf(b)}</span></button>`;
}
function sidebar(rail) {
  return `<aside class="sidebar ${rail ? "rail" : ""}">
    <div class="sb-brand">${logo}<b>MegaBots</b></div>
    <button class="cmd" data-act="palette" title="Search or run a command">${ic.search}<span>Search or ask</span><kbd>Ctrl K</kbd></button>
    <div class="sb-scroll">${NAV.map(navItem).join("")}<div class="rail-sep"></div>
      <div class="sb-label"><span class="eyebrow">Bots</span><button class="icon-btn sm" title="New Bot" data-act="newbot">${ic.plus}</button></div>
      ${BOTS.map((b) => botRow(b)).join("")}<button class="sb-more">${ic.right}Hidden Bots · 2</button></div>
    <div class="sb-low">${LOW.map(navItem).join("")}</div>
    <div class="sb-foot"><div class="me">R</div><div class="who">Rob<small>$0.42 today</small></div><button class="icon-btn ${S.route === "prefs" ? "on" : ""}" title="Settings" data-go="prefs">${ic.gear}</button></div>
  </aside>`;
}
const topbar = (title, sub = "", actions = "", back = "") => `<header class="topbar ${back ? "back" : ""}">${back ? `<button class="icon-btn" data-go="${back}" aria-label="Back">${ic.back}</button>` : ""}<h1>${title}</h1>${sub ? `<span class="sub">${sub}</span>` : ""}<span class="spacer"></span>${actions}</header>`;
const sec = (title, right = "") => `<div class="sec"><h2>${title}</h2><span class="spacer"></span>${right}</div>`;
const sel = (label) => `<button class="btn sm">${label}${ic.chev}</button>`;

// ---------- Home ----------
const H0 = 7, H1 = 11.5, NOW = 9.52, lx = (t) => (((t - H0) / (H1 - H0)) * 100).toFixed(2) + "%";
const LANE = { a: { blocks: [[8, 8.14], [9.03, 9.3], [9.4, NOW, 1]], marks: [9.3] }, d: { blocks: [[7.2, 7.62], [8.72, 9.44]], marks: [9.46] },
  s: { blocks: [[9.3, NOW, 1]], marks: [9.36] }, m: { blocks: [[7.25, 7.75]], marks: [] } };
function lanes() {
  const row = (b) => `<div class="lane" style="--c:${b.color}"><div class="who">${av(b, 18)}<span>${b.name}</span></div><div class="track">
      ${LANE[b.id].blocks.map(([a, z, live]) => `<i class="blk ${live ? "live" : ""}" style="left:${lx(a)};width:calc(${lx(z)} - ${lx(a)})"></i>`).join("")}
      ${LANE[b.id].marks.map((t) => `<i class="mk" style="left:${lx(t)}"></i>`).join("")}</div></div>`;
  return `<div class="lanes"><div class="lane axis"><div></div><div class="track">${[8, 9, 10, 11].map((h) => `<span style="left:${lx(h)}">${h} AM</span>`).join("")}</div></div>
    <div class="lanes-body">${BOTS.map(row).join("")}<div class="nowline"><i style="left:${lx(NOW)}"></i><b style="left:${lx(NOW)}">9:31</b></div></div></div>`;
}
const statsRow = () => `<div class="stats"><div class="stat"><b>7</b>tasks done</div><div class="stat"><b>2</b>routines ran</div><div class="stat"><b>$0.42</b>spent today</div><div class="stat"><b>46%</b>of this month's limit</div><span class="spacer"></span><div class="legend"><span><i></i>Working</span><span><i class="d"></i>Asked you</span></div></div>`;
function tcard(b) {
  const st = stateOf(b);
  const pill = st === "working" ? `<span class="pill"><i class="live-dot" style="--c:${b.color}"></i>LIVE</span>` : st === "needs" ? '<span class="pill signal">NEEDS YOU</span>' : "";
  return `<button class="tcard" data-go="bot:${b.id}" data-open="screen" style="--c:${b.color}"><div class="shot">${desk(b, { thumb: true })}${pill}</div>
    <div class="meta">${avp(b, 20)}<span class="n ell">${b.name}</span><span class="t">${timeOf(b)}</span></div><div class="line ell ${st}">${previewOf(b)}</div></button>`;
}
function nextUp() {
  const open = openItems();
  if (!open.length) return `<div class="allclear enter"><span class="bob">${av(BOTS[0], 44)}</span><div><div class="t">All clear. Nothing needs you.</div><div class="s">Your Bots will ask here when they need a yes, a choice or your hands.</div></div></div>`;
  const id = open[0], w = W[id], b = bot(w.bot);
  return `<div class="next enter" data-w="${id}"><div class="next-top"><span class="lbl">Next up</span><span class="chip">${w.kind}</span><span class="spacer"></span>${w.left ? `<span class="left" data-down="${w.left}">${fmt(w.left)} left</span>` : ""}</div>
      <h3>${w.title}</h3><div class="by">${av(b, 16)}${b.name} asked ${w.ago} ago</div>${askContent(id)}<div class="btns">${askButtons(id)}</div></div>
    <div class="queue">${open.slice(1).map((q) => `<button class="q-row" data-act="sel:${q}">${av(bot(W[q].bot), 22)}<div class="grow"><div class="title ell">${W[q].title}</div><div class="sub">${bot(W[q].bot).name} · ${W[q].kind}</div></div><span class="go">${ic.right}</span></button>`).join("")}</div>`;
}
function home() {
  const n = openItems().length;
  const brief = `${n ? `<b class="sig">${n} ${n === 1 ? "thing needs" : "things need"} you.</b>` : "<b>Nothing needs you.</b>"} ${S.res.w2 ? "Anchor, Do-it-all and Scout are" : "Anchor and Scout are"} working. 7 tasks got done while you were away.`;
  return `${S.phone ? `<header class="topbar"><span style="display:flex;width:22px">${logo}</span><h1>MegaBots</h1><span class="spacer"></span><button class="icon-btn" data-act="palette" aria-label="Search">${ic.search}</button></header>` : ""}
  <div class="scroll"><div class="home">
    <header class="hero enter"><div class="eyebrow">Mon 16 Nov · 9:31 AM</div><h1>Good morning, Rob.</h1><p class="brief">${brief}</p>
      <div class="dispatch" data-act="palette"><span class="ph">Give the team a job, or ask anything</span>${S.phone ? "" : `<button class="pick">${av(BOTS[0], 16)}Anchor picks who${ic.chev}</button>`}<span class="send">${ic.up}</span></div></header>
    <div class="home-grid">
      <section>${sec(`Needs you${n ? ` <span class="count signal" style="margin-left:6px;vertical-align:1px;display:inline-block">${n}</span>` : ""}`, `<button class="more" data-go="waiting">Open the list${ic.right}</button>`)}<div id="nextup">${nextUp()}</div></section>
      <section>${sec("Your team", `<button class="more" data-go="screens">${ic.grid}All screens</button>`)}<div class="team">${BOTS.map(tcard).join("")}</div></section>
    </div>
    <section>${sec("Today", `<button class="more" data-go="activity">All activity${ic.right}</button>`)}<div class="card">${lanes()}${statsRow()}</div></section>
  </div></div>`;
}

// ---------- Chat ----------
function trail(b) {
  return `<div class="trail"><div class="trail-head"><i class="spin" style="--c:${b.color}"></i>Working<span class="mono" data-up="42">0:42</span><span class="spacer"></span><button class="btn ghost sm" data-act="screen">Watch</button><button class="btn ghost sm">Stop</button></div>
    <div class="steps" data-steps="${b.id}" data-max="3">${stepsHtml(b, 3)}</div></div>`;
}
const doneTrail = (t) => `<div class="trail done"><div class="trail-head">${ic.check}<span>${t}</span>${ic.right}</div></div>`;
function thread(b) {
  if (b.id === "a") return `<div class="day">Today · 9:02 AM</div><div class="msg user">Morning. What needs me today?</div>${doneTrail("Worked for 38 seconds · 6 steps · $0.02")}
    <div class="msg"><p>Three things need you, in this order:</p><ul><li><b>Reply to Lena</b> about Thursday's interview. I drafted it below.</li><li><b>A sign-in code</b> for the lease portal. Do-it-all is waiting on it.</li><li><b>Pick a venue</b> for the workshop. Scout found two, both fine.</li></ul></div>
    ${ask("w1")}<div class="msg user">Looks good. Before I approve, check my calendar for Thursday?</div>${trail(b)}`;
  if (b.id === "d") return `<div class="day">Today · 9:20 AM</div><div class="msg user">Renew the lease on the landlord's portal. The signed PDF is in the Library.</div>${doneTrail("Worked for 6 minutes · 11 steps · $0.04")}
    <div class="msg"><p>The renewal form is filled in and the PDF is attached. One step is left that only you can do.</p></div>${ask("w2")}
    ${S.res.w2 ? `<div class="msg"><p>Thanks, I'm in. Submitting the renewal now. I'll send you the confirmation when it lands.</p></div><div class="trail"><div class="trail-head"><i class="spin" style="--c:${b.color}"></i>Working<span class="mono" data-up="5">0:05</span><span class="spacer"></span><button class="btn ghost sm" data-act="screen">Watch</button></div><div class="steps">${stepsHtml(b, 2)}</div></div>` : ""}`;
  if (b.id === "s") return `<div class="day">Today · 9:18 AM</div><div class="msg user">Find a venue for the December workshop. Around 40 people, under $500.</div>
    <div class="msg"><p>Two places fit. I'm still reading reviews for both, but you can choose now if one stands out.</p></div>${ask("w3")}${trail(b)}`;
  return `<div class="day">Today · 7:45 AM</div><div class="msg"><p>Thursday's newsletter is ready for you. Version 2 has a shorter intro and the workshop date.</p></div>
    <button class="ask" data-act="ropen:r2" style="display:flex;gap:14px;padding:10px;align-items:center;max-width:440px"><span style="width:132px;border-radius:8px;overflow:hidden;flex-shrink:0">${art("doc")}</span><span style="flex:1;min-width:0"><span class="eyebrow" style="color:var(--signal);display:block;margin-bottom:6px">Ready to review</span><b style="font-weight:600;font-size:14px;display:block">Thursday newsletter</b><span class="mono" style="font-size:11.5px;color:var(--text-3)">Doc · v2</span></span>${ic.right}</button>`;
}
function chat(b) {
  const st = stateOf(b), on = S.panel === "screen";
  const status = st === "working" ? `<em>Working</em>` : st === "needs" ? '<em class="needs">Needs you</em>' : "Asleep";
  return `<header class="topbar ${S.phone ? "back" : ""}">${S.phone ? `<button class="icon-btn" data-go="bots" aria-label="Back">${ic.back}</button>` : ""}
      <button class="who-btn" data-act="details" style="--c:${b.color};min-width:0">${avp(b, 30)}<div style="min-width:0"><div class="n">${b.name}${b.primary ? star : ""}</div><div class="s ell">${b.title} · ${status}</div></div></button><span class="spacer"></span>
      <button class="watch ${on ? "on" : ""}" data-act="screen" title="Watch ${b.name}'s screen"><span class="mini">${desk(b, { thumb: true })}</span><span class="lb">${on ? "Watching" : "Watch"}<small>${st === "working" ? `<i class="live-dot" style="--c:${b.color}"></i>LIVE` : st === "needs" ? "PAUSED" : "ASLEEP"}</small></span></button>
      ${S.phone ? "" : `<button class="icon-btn ${S.panel === "details" ? "on" : ""}" data-act="details" title="Details">${ic.panel}</button>`}</header>
    <div class="scroll chat-scroll"><div class="chat-col enter">${thread(b)}</div></div>
    <div class="composer-wrap"><div class="composer"><div class="ta">Message ${b.name}</div><div class="foot"><button class="icon-btn" title="Attach">${ic.clip}</button><button class="pick">Opus 5.5${ic.chev}</button>${S.phone ? "" : `<button class="pick">High effort${ic.chev}</button>`}<span class="spacer"></span><button class="icon-btn" title="Voice typing">${ic.mic}</button><span class="send">${ic.up}</span></div></div></div>`;
}

// ---------- The Bot's screen, docked beside the chat or big ----------
function screen(b) {
  const st = stateOf(b), hands = b.id === "d" && !S.res.w2;
  const narr = st === "working" ? `<b>${b.name} is working.</b><span data-now="${b.id}">${previewOf(b)}</span>` : hands ? `<b>${b.name} is waiting for you.</b>It stopped at a sign-in code it can't see.` : `<b>${b.name}'s computer is asleep.</b>It wakes up when ${b.name} has work.`;
  return `<aside class="sheet side screen ${st === "working" ? "working" : ""} ${hands ? "hands" : ""} ${S.control ? "mine" : ""} ${S.big || S.phone ? "big" : ""}" style="--c:${b.color}" id="screen">
    <div class="side-head">${S.phone ? `<button class="icon-btn" data-act="close-panel" aria-label="Back" style="margin-left:-12px">${ic.back}</button>` : ""}<div class="t">${av(b, 22)}<span class="n ell">${b.name}'s computer</span>
        <span class="modechip"><span class="chip mono m-watch">${st === "working" ? `<i class="live-dot" style="--c:${b.color}"></i>LIVE` : "ASLEEP"}</span><span class="chip mono signal m-hands">NEEDS YOUR HANDS</span><span class="chip mono you m-mine">YOU'RE DRIVING · <span data-up="0" id="ctl">0:00</span></span></span></div>
      ${S.phone ? "" : `<button class="icon-btn" title="All screens" data-go="screens">${ic.grid}</button><button class="icon-btn" title="${S.big ? "Dock beside the chat" : "Make it big"}" data-act="big">${ic.grow}</button><button class="icon-btn" title="Close" data-act="close-panel">${ic.x}</button>`}</div>
    <div class="mon-wrap"><div class="banner">${ic.hand}<div class="grow"><b>${b.name} needs your hands.</b> Type the 6-digit code from your phone, then hand back.</div>${S.phone ? "" : '<button class="btn signal sm" data-act="take">Take control</button>'}</div>
      <div class="monitor" data-act="type">${desk(b)}</div></div>
    <div class="steps-live"><div class="eyebrow">What ${b.name} is doing</div><div data-steps="${b.id}" style="display:flex;flex-direction:column;gap:9px">${stepsHtml(b)}</div></div>
    <div class="side-foot"><div class="f-watch"><div class="st">${narr}</div>${st === "asleep" ? '<button class="btn lg">Wake it up</button>' : `<button class="btn ${hands ? "signal" : "primary"} lg" data-act="take">${ic.hand}Take control</button>`}</div>
      <div class="f-mine"><div class="st"><b>You have the mouse and keyboard.</b>${b.name} is paused. It takes a fresh look when you hand back.</div><div class="tools"><button class="btn sm">${ic.clip}Paste</button><button class="btn sm">${ic.keys}Keys</button></div><button class="btn you lg" data-act="give">${hands ? "Done, hand back" : "Give back control"}</button></div></div>
  </aside>`;
}
function details(b) {
  const tabs = ["Overview", "Profile", "Settings"];
  const overview = `<div>${sec("Computer")}<button class="card" data-act="screen" style="display:flex;align-items:center;gap:12px;padding:8px;width:100%"><span style="width:96px;border-radius:7px;overflow:hidden;flex-shrink:0">${desk(b, { thumb: true })}</span><span style="flex:1;min-width:0"><b style="font-weight:500;font-size:13.5px;display:block">${stateOf(b) === "asleep" ? "Asleep" : "Awake"}</b><span class="ell" style="font-size:12.5px;color:var(--text-3);display:block">${previewOf(b)}</span></span>${ic.right}</button></div>
    <div>${sec("Routines", `<button class="more">${ic.plus}New</button>`)}<div class="card">
      <div class="row"><div class="grow"><div class="title">Morning briefing</div><div class="sub">Weekdays at 8:00 AM · Next: tomorrow</div></div><span class="switch on"></span></div>
      <div class="row"><div class="grow"><div class="title">Inbox check</div><div class="sub">Every day at 9:15 AM</div></div><span class="switch on"></span></div>
      <div class="row"><div class="grow"><div class="title">Deadline watch</div><div class="sub">Paused</div></div><span class="switch"></span></div></div></div>
    <div>${sec("This month")}<div class="card"><div class="stats" style="border:0"><div class="stat"><b>61</b>tasks</div><div class="stat"><b>$5.20</b>spent</div></div></div></div>`;
  const profile = `<div>${sec("Lane", `<button class="more">${ic.edit}Edit</button>`)}<div class="card dl"><div><div class="k">Owns</div><div class="v">Coordination, the morning briefing, inbox and calendar, and the waiting list.</div></div><div><div class="k">Doesn't</div><div class="v">Deep research or browser chores. Never sends, posts or pays without a yes.</div></div><div><div class="k">Reports to</div><div class="v">Rob</div></div></div></div>
    <div>${sec("Soul", `<button class="more">${ic.edit}Edit</button>`)}<div class="card dl"><div><div class="v" style="color:var(--text-2)">Calm, direct chief of staff. Leads with what needs Rob, one question at a time, in plain words.</div></div></div></div>`;
  return `<aside class="sheet side"><div class="side-head"><div class="t">${avp(b, 30)}<div style="min-width:0"><div class="n">${b.name}</div><div style="font-size:12px;color:var(--text-3)">${b.title} · Claude Code</div></div></div><button class="icon-btn" title="Close" data-act="close-panel">${ic.x}</button></div>
    <div class="tabs">${tabs.map((t) => `<button class="${t === S.dtab ? "on" : ""}" data-act="dtab:${t}">${t}</button>`).join("")}</div>
    <div class="scroll"><div class="side-body enter">${S.dtab === "Profile" ? profile : overview}</div></div></aside>`;
}
function screens() {
  const count = (s) => BOTS.filter((b) => stateOf(b) === s).length;
  return `${topbar("All screens", `${count("working")} working · ${count("needs")} need you · ${count("asleep")} asleep`, "", S.phone ? "more" : "")}<div class="scroll"><div class="wall enter">${BOTS.map((b) => {
    const st = stateOf(b);
    return `<button class="wtile ${st}" data-go="bot:${b.id}" data-open="screen" style="--c:${b.color}"><div class="hd">${avp(b, 22)}<span class="n">${b.name}</span><span class="s ell">${previewOf(b)}</span>${st === "working" ? `<span class="chip mono"><i class="live-dot" style="--c:${b.color}"></i>LIVE</span>` : st === "needs" ? '<span class="chip mono signal">NEEDS YOUR HANDS</span>' : '<span class="chip mono">ASLEEP</span>'}</div><div class="monitor">${desk(b)}</div></button>`;
  }).join("")}</div></div>`;
}

// ---------- Waiting on you ----------
function waiting() {
  const open = openItems();
  if (!open.includes(S.sel)) S.sel = open[0] || null;
  const row = (id) => { const w = W[id], b = bot(w.bot); return `<button class="in-row ${id === S.sel && !S.phone ? "on" : ""}" data-act="sel:${id}" data-w="${id}">${av(b, 24)}<div class="grow"><div class="title">${w.title}</div><div class="sub">${b.name} · ${w.kind}</div></div><span class="t ${w.left ? "sig" : ""}">${w.left ? "28m left" : w.ago}</span></button>`; };
  const list = `<div class="in-list">${open.length ? `<div class="in-sec eyebrow" style="color:var(--signal)">Needs you · ${open.length}</div>${open.map(row).join("")}` : ""}
      <div class="in-sec eyebrow">Waiting on others · 1</div><button class="in-row">${av(BOTS[0], 24)}<div class="grow"><div class="title">Offer reply from the recruiter</div><div class="sub">Anchor · since Friday</div></div><span class="t">3d</span></button>
      <div class="in-sec eyebrow">Parked · 2</div><button class="in-row" style="opacity:.6">${av(BOTS[3], 24)}<div class="grow"><div class="title">Rename the newsletter</div><div class="sub">Muse · parked until Dec 1</div></div></button></div>`;
  const empty = `<div class="empty enter"><span class="bob">${av(BOTS[0], 72)}</span><div class="t">All clear</div><div class="s">Nothing needs you right now. Your Bots will ask here when they need a yes, a choice or your hands.</div><button class="btn" data-act="palette">${ic.bolt}Give a Bot a job</button></div>`;
  let detail = empty;
  if (S.sel) {
    const id = S.sel, w = W[id], b = bot(w.bot);
    detail = `<div class="body scroll"><div class="enter"><div style="display:flex;gap:8px;align-items:center"><span class="eyebrow" style="color:var(--signal)">${w.kind}</span><span class="chip">${w.tag}</span><span class="spacer"></span>${w.left ? `<span class="mono" style="font-size:11.5px;color:var(--signal)" data-down="${w.left}">${fmt(w.left)} left</span>` : ""}</div>
        <h2>${w.title}</h2><div class="by">${av(b, 18)}${b.name} asked ${w.ago} ago<button class="more" data-go="bot:${b.id}" style="margin-left:auto;font-size:12.5px;color:var(--text-3);display:inline-flex;gap:4px;align-items:center">${ic.chat}Open the chat</button></div>
        ${askContent(id, true)}<div class="nextstep">${ic.right}<span>${w.next}</span></div></div></div>
      <div class="actbar" data-w="${id}">${askButtons(id)}<button class="btn ghost">Park</button><span class="spacer"></span><span class="hint"><kbd>J</kbd><kbd>K</kbd>next and previous</span></div>`;
  }
  if (S.phone) return S.detail && S.sel ? `${topbar("Waiting on you", "", "", "waiting")}<div class="in-detail" style="flex:1">${detail}</div>` : `${topbar("Waiting on you")}<div class="inbox scroll">${open.length ? "" : empty}${list}</div>`;
  return `${topbar("Waiting on you", open.length ? `${open.length} need you` : "All clear")}<div class="inbox">${list}<div class="in-detail">${detail}</div></div>`;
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
function review() {
  const card = (r) => { const b = bot(r.bot); return `<button class="gcard" data-act="ropen:${r.id}"><div class="pv">${art(r.art)}</div><div class="t ell">${r.title}</div><div class="m">${av(b, 16)}<span class="ell">${b.name}</span><span class="mono">${r.kind} · v${r.v}</span></div><div style="padding:0 4px;display:flex;align-items:center">${rstatus(r)}<span class="spacer"></span><span class="mono" style="font-size:11px;color:var(--text-3)">${r.when}</span></div></button>`; };
  return `${topbar("Review", "Things your Bots made for you")}<div class="scroll"><div class="page"><div class="col enter" style="max-width:1000px">
    <div class="toolbar"><div class="seg" data-seg><button class="on">Needs review<span class="n">${reviewOpen()}</span></button><button>Everything</button><button>Approved</button></div><span class="spacer"></span>${sel("All Bots")}${sel("All kinds")}</div>
    <div class="gallery">${R.map(card).join("")}</div></div></div></div>`;
}
function reviewItem() {
  const r = R.find((x) => x.id === S.rsel), b = bot(r.bot), done = S.rdone[r.id] || (r.status !== "review" && r.status);
  return `${topbar(r.title, `${r.kind}`, `<div class="vers">${Array.from({ length: r.v }, (_, i) => `<button class="${i + 1 === r.v ? "on" : ""}">v${i + 1}</button>`).join("")}</div>`, "review")}
    <div class="rv"><div class="rv-stage"><div class="rv-tools"><div class="seg"><button class="${S.rdev === "desktop" ? "on" : ""}" data-act="rdev:desktop">${ic.monitor}Desktop</button><button class="${S.rdev === "phone" ? "on" : ""}" data-act="rdev:phone">${ic.phone}Phone</button></div><span class="spacer"></span><button class="btn ghost sm">${ic.open}Open full size</button></div>
        <div class="rv-canvas"><div class="frame ${S.rdev === "phone" ? "ph" : ""}" id="rframe">${art(r.art)}</div></div></div>
      <div class="rv-rail"><div class="body"><div>${rstatus(r)}</div><h2>${r.title}</h2><div class="by" style="display:flex;gap:8px;align-items:center;font-size:13px;color:var(--text-3);margin-top:-10px">${av(b, 18)}${b.name} · version ${r.v} · ${r.when}</div>
          <div><div class="eyebrow" style="margin-bottom:10px">What changed in v${r.v}</div><ul class="changes"><li>${ic.check}<span>Shorter headline, as you asked.</span></li><li>${ic.check}<span>Added the date and the Roma Norte venue.</span></li><li>${ic.check}<span>Sign-up button now sits above the fold on phones.</span></li></ul></div>
          <div><div class="eyebrow" style="margin-bottom:10px">Your notes</div><div class="note">Tell ${b.name} what to change…</div></div></div>
        <div class="actbar">${done ? `<span style="font-size:13px;color:var(--text-3)">${done === "approved" ? `Approved. ${b.name} can use it.` : `${b.name} is working on your changes.`}</span>` : `<button class="btn primary" data-act="rres:approved">Approve</button><button class="btn" data-act="rres:changes">Ask for changes</button>`}</div></div></div>`;
}

// ---------- Activity, Routines, Library, Memory, Settings ----------
const feedRow = (t, b, html, chip = "") => `<div class="row"><span class="time">${t}</span>${av(b, 20)}<div class="grow txt">${html}</div>${chip}</div>`;
const activity = () => `${topbar("Activity", "", "", S.phone ? "more" : "")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="toolbar">${sel("All Bots")}<div class="seg" data-seg>${["Everything", "Tasks", "Approvals", "Routines", "Files"].map((x, i) => `<button class="${i ? "" : "on"}">${x}</button>`).join("")}</div></div>
  <div class="card" style="margin-bottom:8px">${lanes()}${statsRow()}</div>
  <div class="eyebrow daylbl">Today</div><div class="card feed">
    ${feedRow("9:31", BOTS[1], "<b>Do-it-all</b> stopped at a sign-in code on the lease portal", '<span class="chip signal">Needs your hands</span>')}
    ${feedRow("9:28", BOTS[0], "<b>Anchor</b> asked to send the reply to Lena", '<span class="chip signal">Needs your OK</span>')}
    ${feedRow("9:20", BOTS[2], "<b>Scout</b> started: Find a venue for the December workshop")}
    ${feedRow("9:02", BOTS[1], "<b>You</b> denied: Push to a remote repository", '<span class="chip">Denied</span>')}
    ${feedRow("8:00", BOTS[0], "<b>Anchor</b> ran the routine Morning briefing", '<span class="chip">Routine</span>')}
    ${feedRow("7:45", BOTS[3], "<b>Muse</b> sent Thursday newsletter v2 for review", '<span class="chip">Review</span>')}</div>
  <div class="eyebrow daylbl">Yesterday</div><div class="card feed">
    ${feedRow("6:12", BOTS[2], "<b>Scout</b> handed off to <b>Muse</b>: Summarize the three sources")}
    ${feedRow("5:40", BOTS[1], "<b>Do-it-all</b> finished: Clean up the Downloads folder", '<span class="chip mono">$0.03</span>')}</div>
</div></div></div>`;
const rtRow = (name, when, last, on) => `<div class="row"><div class="grow"><div class="title">${name}</div><div class="sub">${when}</div></div><div class="sub mono" style="width:150px;margin:0;font-size:11.5px">${last}</div><span class="switch ${on ? "on" : ""}"></span><button class="icon-btn sm">${ic.more}</button></div>`;
const routines = () => `${topbar("Routines", "", `<button class="btn sm">Templates</button><button class="btn primary sm">${ic.plus}New routine</button>`, S.phone ? "more" : "")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="sec">${av(BOTS[0], 18)}<h2>Anchor</h2></div><div class="card" style="margin-bottom:24px">${rtRow("Morning briefing", "Weekdays at 8:00 AM · Next: tomorrow", "Ran today 8:00", true)}${rtRow("Inbox check", "Every day at 9:15 AM", "Ran today 9:15", true)}${rtRow("Deadline watch", "Every day at 9:00 AM · Paused", "Hasn't run yet", false)}</div>
  <div class="sec">${av(BOTS[2], 18)}<h2>Scout</h2></div><div class="card">${rtRow("Weekly market scan", "Mondays at 7:00 AM · Next: Mon", "Ran Nov 9", true)}</div></div></div></div>`;
const libRow = (icon, name, meta) => `<div class="row"><div class="thumb">${icon}</div><div class="grow"><div class="title">${name}</div><div class="sub">${meta}</div></div><div class="hover-acts"><button class="icon-btn" title="Open">${ic.open}</button><button class="icon-btn" title="Download">${ic.download}</button><button class="icon-btn" title="Go to the chat">${ic.chat}</button></div></div>`;
const library = () => `${topbar("Library", "5 files", "", S.phone ? "more" : "")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="toolbar"><div class="search" style="flex:1;max-width:320px">${ic.search}Search files</div>${sel("All Bots")}<span class="spacer"></span><div class="seg" data-seg>${["All", "Docs", "Sheets", "PDFs", "Images"].map((x, i) => `<button class="${i ? "" : "on"}">${x}</button>`).join("")}</div></div>
  <div class="card">${libRow(ic.file, "workshop-venues.pdf", "Scout · 214 KB · Today 9:12 AM")}${libRow(ic.file, "newsletter-draft.md", "Muse · 6 KB · Today 7:45 AM")}${libRow(ic.image, "lease-page-3.png", "You sent it to Do-it-all · 1.2 MB · Yesterday")}${libRow(ic.file, "march-invoices.xlsx", "Do-it-all · 48 KB · Nov 14")}${libRow(ic.file, "interview-notes.txt", "You sent it to Anchor · 2 KB · Nov 13")}</div></div></div></div>`;
const memRow = (t, pinned) => `<div class="row" style="min-height:44px"><div class="grow" style="font-size:13.5px;line-height:1.5">${t}</div>${pinned ? `<span style="color:var(--text-2);display:flex">${ic.pin}</span>` : ""}<div class="hover-acts"><button class="icon-btn sm" title="Edit">${ic.edit}</button><button class="icon-btn sm" title="Delete">${ic.trash}</button></div></div>`;
const memCard = (title, sub, rows) => `<div class="card" style="margin-bottom:12px"><div class="card-head">${title}<span class="sub">${sub}</span><span class="spacer"></span><button class="icon-btn sm" title="Add a line">${ic.plus}</button></div>${rows}</div>`;
const memory = () => `${topbar("Memory", "", "", S.phone ? "more" : "")}<div class="scroll"><div class="page"><div class="col enter">
  <div class="toolbar"><div class="search" style="flex:1">${ic.search}Search past chats and memory</div></div>
  <div class="tabs" style="margin:0 0 16px;padding:0">${["Shared", "Anchor", "Do-it-all", "Scout", "Muse"].map((x, i) => `<button class="${i === 1 ? "on" : ""}">${x}</button>`).join("")}</div>
  ${memCard("Job", "What this Bot is for", memRow("Chief of staff and main Bot. Owns the morning briefing, inbox and calendar, and the waiting list."))}
  ${memCard("Rules", "How you want it to work", memRow("Draft things for approval. Never send, post, pay or delete on your own.", true) + memRow("Keep messages short and lead with what needs Rob."))}
  ${memCard("Work log", "Dated notes from recent work", memRow('<span class="chip mono" style="margin-right:8px">Nov 16</span>Lena prefers mornings for calls.'))}</div></div></div>`;
const STABS = ["General", "Notifications", "Approval rules", "House rules", "Usage", "Computer", "Logins"];
const prefs = () => `${topbar("Settings", "", "", S.phone ? "more" : "")}<div class="scroll"><div class="page"><div class="settings enter">${S.phone ? "" : `<nav class="snav">${STABS.map((x) => `<button class="${x === S.stab ? "on" : ""}">${x}</button>`).join("")}</nav>`}<div>
  <h2 class="s-title">Approval rules</h2><p class="s-lead">Bots ask you before they act on the outside world. Rules let you answer ahead of time. The most specific rule wins.</p>
  <div class="card" style="margin-bottom:24px"><div class="card-head">Always asks you first<span class="sub">A rule can't switch these off</span></div><ul class="bullets"><li>Sending emails and messages</li><li>Posting in public</li><li>Paying for anything</li><li>Going live: production deploys and publishing</li></ul></div>
  ${sec("Your rules", `<button class="btn primary sm">${ic.plus}New rule</button>`)}<div class="card">
    <div class="row"><div class="grow"><div class="title">Do-it-all may push to feature branches</div><div class="sub">git push to branches that are not main · Do-it-all only</div></div><span class="chip ok">Allow</span><span class="switch on"></span></div>
    <div class="row"><div class="grow"><div class="title">Ask once per task for file moves</div><div class="sub">Moving or renaming files · All Bots</div></div><span class="chip">Ask once</span><span class="switch on"></span></div></div></div></div></div></div>`;

// ---------- Command bar ----------
function palRows(q) {
  q = q.trim().toLowerCase();
  const groups = [
    ["Needs you", openItems().map((id) => [av(bot(W[id].bot), 18), W[id].title, W[id].kind, `sel:${id}`])],
    ["Go to", [[ic.home, "Home", "", "go:home"], [ic.grid, "All screens", "Every Bot's computer at once", "go:screens"], [ic.review, "Review", `${reviewOpen()} waiting`, "go:review"], [ic.pulse, "Activity", "", "go:activity"], [ic.gear, "Settings", "", "go:prefs"]]],
    ["Bots", BOTS.map((b) => [av(b, 18), `Talk to ${b.name}`, b.title, `go:bot:${b.id}`])],
    ["Do", [[ic.plus, "New Bot", "", "newbot"], [ic.hand, "Take control of Do-it-all's computer", "", "hands"], [ic.moon, "Put every Bot to sleep", "", "pal-close"]]],
  ];
  let first = true;
  const out = groups.map(([name, rows]) => {
    const hit = rows.filter((r) => !q || (r[1] + " " + r[2]).toLowerCase().includes(q));
    if (!hit.length) return "";
    return `<div class="eyebrow">${name}</div>${hit.map(([icon, t, s, act]) => { const on = first; first = false; return `<button class="pal-row ${on ? "on" : ""}" data-act="${act}">${icon}<span class="grow ell">${t}${s ? `<small>${s}</small>` : ""}</span>${on ? "<kbd>Enter</kbd>" : ""}</button>`; }).join("")}`;
  }).join("");
  return out || `<div class="pal-row" style="height:56px">${av(BOTS[0], 18)}<span class="grow">Give this job to Anchor: “${q}”</span><kbd>Enter</kbd></div>`;
}
const palette = () => `<div class="backdrop" data-act="pal-close"><div class="palette" data-stop role="dialog" aria-label="Search or ask">
  <div class="pal-in">${ic.search}<input id="pal-input" placeholder="Search, jump somewhere, or give a Bot a job" autocomplete="off" aria-label="Search or ask"><kbd>Esc</kbd></div>
  <div class="pal-list" id="pal-list">${palRows("")}</div><div class="pal-foot"><span><kbd>↑</kbd><kbd>↓</kbd>move</span><span><kbd>Enter</kbd>open</span></div></div></div>`;
const newBot = () => {
  const b = { color: "#4fb5a5", shape: "pebble" }, COLORS = ["#f5f5f5", "#e5484d", "#e8702e", "#4cc06a", "#4fb5a5", "#3b82f6", "#8b5cf6", "#e64a9c", "#7a7a7a"];
  return `<div class="backdrop" data-act="pal-close" style="align-items:center;padding:16px"><div class="palette" data-stop style="width:720px" role="dialog" aria-label="New Bot">
    <div class="side-head" style="height:52px"><div class="t"><span class="n">New Bot</span></div><button class="icon-btn" data-act="pal-close" title="Close">${ic.x}</button></div>
    <div class="nb"><div class="nb-look">${av(b, 88)}<div class="nb-shapes">${Object.keys(SHAPES).map((s) => `<button class="${s === b.shape ? "on" : ""}" aria-label="${s}">${av({ color: b.color, shape: s }, 28)}</button>`).join("")}</div><div class="nb-colors">${COLORS.map((c) => `<button class="${c === b.color ? "on" : ""}" style="background:${c}" aria-label="Colour"></button>`).join("")}</div></div>
      <div style="display:flex;flex-direction:column;gap:14px;min-width:0"><div class="field"><label>Name</label><div class="input">Atlas</div></div><div class="field"><label>Job, in one line</label><div class="input">Travel and logistics</div></div><div class="field"><label>Soul</label><div class="input" style="height:76px;align-items:flex-start;padding-top:8px">Organized and calm. Books nothing without a yes.</div><span class="hint">Personality and focus. You can change it later.</span></div></div></div>
    <div class="actbar"><button class="btn ghost">${ic.bolt}Let Anchor draft it</button><span class="spacer"></span><button class="btn" data-act="pal-close">Cancel</button><button class="btn primary" data-act="pal-close">Create Bot</button></div></div></div>`;
};

// ---------- Shells ----------
const PAGES = { home, waiting, review, "review-item": reviewItem, activity, routines, library, memory, prefs, screens };
const isBot = () => S.route.startsWith("bot:");
function deskApp() {
  const b = isBot() ? bot(S.route.slice(4)) : null, scr = b && S.panel === "screen";
  const side = b ? (scr ? screen(b) : S.panel === "details" ? details(b) : "") : "";
  return `<div class="app">${sidebar(scr)}<main class="sheet ${scr ? "narrow" : ""}">${b ? chat(b) : PAGES[S.route]()}</main>${side}</div>`;
}
const TABS = [["home", "Home", ic.home], ["bots", "Bots", ic.bots], ["waiting", "Waiting", ic.inbox], ["review", "Review", ic.review], ["more", "More", ic.menu]];
const tabbar = () => `<nav class="tabbar">${TABS.map(([id, t, icon]) => `<button class="${isOn(id) ? "on" : ""}" data-go="${id}">${icon}${t}${navCount(id)}</button>`).join("")}</nav>`;
function phoneApp() {
  const r = S.route, b = isBot() ? bot(r.slice(4)) : null;
  if (b) return `<div class="app">${S.panel === "screen" ? screen(b) : `<main class="sheet">${chat(b)}</main>`}</div>`;
  let page;
  if (r === "bots") page = `${topbar("Bots", "", `<button class="icon-btn" data-act="palette" aria-label="Search">${ic.search}</button><button class="icon-btn" data-act="newbot" aria-label="New Bot">${ic.plus}</button>`)}<div class="scroll list enter">${BOTS.map((x) => botRow(x, 40)).join("")}</div>`;
  else if (r === "more") page = `${topbar("More")}<div class="scroll list enter">${[["activity", "Activity", ic.pulse], ["screens", "All screens", ic.grid], ...LOW, ["prefs", "Settings", ic.gear]].map(([id, t, icon]) => `<button class="nav-item" data-go="${id}">${icon}<span>${t}</span>${ic.right}</button>`).join("")}</div>`;
  else page = PAGES[r]();
  const tabs = ["home", "bots", "waiting", "review", "more"].includes(r) && !(r === "waiting" && S.detail);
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
  S.route = route; S.detail = false; S.control = false; S.big = false; S.palette = false; S.newbot = false;
  S.panel = open || null;
  render();
}
function resolve(id, how) {
  S.res[id] = how;
  document.querySelectorAll(`[data-w="${id}"]`).forEach((el) => { const r = el.querySelector(".receipt"); if (r) r.innerHTML = receiptHtml(id, how); el.classList.add("done"); if (how === "denied") el.classList.add("denied"); if (el.classList.contains("next")) { el.style.transition = "opacity .25s, transform .25s"; el.style.opacity = "0"; el.style.transform = "translateY(-6px)"; } });
  toast({ approved: "Approved. Anchor sent it.", denied: "Denied. Nothing was sent.", done: "Handed back. Do-it-all is taking a fresh look.", picked: "Got it. Scout is booking a visit." }[how]);
  setTimeout(() => { S.detail = false; if (S.route === "home" || S.route === "waiting" || id === "w2") render(); else refreshChrome(); }, id === "w2" ? 250 : 520);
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
    if (act === "details") { if (S.phone) return; S.panel = S.panel === "details" ? null : "details"; return render(); }
    if (act === "dtab") { S.dtab = p1; return render(); }
    if (act === "close-panel") { S.panel = null; S.control = false; S.big = false; return render(); }
    if (act === "big") { S.big = !S.big; document.getElementById("screen").classList.toggle("big", S.big); return; }
    if (act === "take") { S.control = true; const el = document.getElementById("screen"); el.classList.add("mine"); document.getElementById("ctl").dataset.up = "0"; return; }
    if (act === "give") { S.control = false; const el = document.getElementById("screen"); el.classList.remove("mine"); if (S.route === "bot:d" && !S.res.w2) return resolve("w2", "done"); return toast("Handed back. The Bot is taking a fresh look."); }
    if (act === "type") { if (!S.control || S.route !== "bot:d" || S.typed) return; S.typed = true; [..."481207"].forEach((d, i) => setTimeout(() => { const box = document.querySelectorAll("#screen .boxes i")[i]; if (box) { box.textContent = d; box.classList.remove("f"); } }, 160 * i)); return; }
    if (act === "hands") { S.palette = false; S.route = "bot:d"; S.panel = "screen"; S.control = true; S.big = false; S.detail = false; return render(); }
    if (act === "res") return resolve(p1, p2);
    if (act === "sel") { S.palette = false; S.sel = p1; S.detail = true; if (S.route !== "waiting") { S.route = "waiting"; S.panel = null; } return render(); }
    if (act === "ropen") { S.rsel = p1; S.rdev = "desktop"; return go("review-item"); }
    if (act === "rdev") { S.rdev = p1; return render(); }
    if (act === "rres") { S.rdone[S.rsel] = p1; toast(p1 === "approved" ? "Approved." : "Sent back with your notes."); return render(); }
    return;
  }
  if (g) go(g.dataset.go, g.dataset.open);
});
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); S.palette = !S.palette; return render(); }
  if (e.key === "Escape") { if (S.palette || S.newbot) { S.palette = false; S.newbot = false; return render(); } if (S.big) { S.big = false; return render(); } }
  if (S.palette) { if (e.key === "Enter") { const r = root.querySelector(".pal-row.on"); if (r) r.click(); } return; }
  if (S.route === "waiting" && !e.ctrlKey && !e.metaKey) {
    const k = e.key.toLowerCase(), open = openItems(), i = open.indexOf(S.sel);
    if (k === "j" && i < open.length - 1) { S.sel = open[i + 1]; render(); }
    if (k === "k" && i > 0) { S.sel = open[i - 1]; render(); }
    if (S.sel === "w1" && k === "a") resolve("w1", "approved");
    if (S.sel === "w1" && k === "d") resolve("w1", "denied");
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
const PRESETS = {
  home: {}, chat: { route: "bot:a" }, "chat-screen": { route: "bot:a", panel: "screen" }, control: { route: "bot:a", panel: "screen", control: true },
  hands: { route: "bot:d", panel: "screen" }, "hands-control": { route: "bot:d", panel: "screen", control: true, typed: true }, "hands-chat": { route: "bot:d" },
  screens: { route: "screens" }, waiting: { route: "waiting", sel: "w1" }, "waiting-item": { route: "waiting", sel: "w1", detail: true }, "waiting-decision": { route: "waiting", sel: "w3" },
  "waiting-empty": { route: "waiting", res: { w1: "approved", w2: "done", w3: "picked" } }, review: { route: "review" }, "review-item": { route: "review-item" },
  activity: { route: "activity" }, palette: { palette: true }, routines: { route: "routines" }, library: { route: "library" }, memory: { route: "memory" }, prefs: { route: "prefs" },
  bots: { route: "bots" }, "new-bot": { newbot: true }, details: { route: "bot:a", panel: "details" },
};
Object.assign(S, PRESETS[q.get("s")] || {});
const mq = window.matchMedia("(max-width: 760px)");
const setPhone = () => { S.phone = q.get("phone") ? true : mq.matches; render(); };
mq.addEventListener("change", setPhone);
setPhone();
