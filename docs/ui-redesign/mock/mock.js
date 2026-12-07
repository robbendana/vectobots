// MegaBots UI redesign mockups. Static pictures of the target design, with made-up data.
// Open index.html?s=<screen> (add &phone=1 for the phone frame). Not production code.

// --- Bot avatars (same drawing code as web/app.js) ---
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
const av = (b, size) => `<svg class="avatar" viewBox="0 0 48 48" width="${size}" height="${size}" style="overflow:visible">${SHAPES[b.shape](b.color, visor(b.color))}</svg>`;

// --- Icons (16px line icons, 1.6 stroke) ---
const I = (d) => `<svg class="i" viewBox="0 0 24 24">${d}</svg>`;
const ic = {
  search: I('<circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/>'),
  plus: I('<path d="M12 5v14M5 12h14"/>'),
  inbox: I('<path d="M4 13l2.5-7.5h11L20 13v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1z"/><path d="M4 13h4.5l1 2.5h5l1-2.5H20"/>'),
  pulse: I('<path d="M3 12h4l2.5-6 4 12 2.5-6h5"/>'),
  repeat: I('<path d="M4 11V9a3 3 0 0 1 3-3h11l-3-3M20 13v2a3 3 0 0 1-3 3H6l3 3"/>'),
  folder: I('<path d="M3.5 7a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8A1.5 1.5 0 0 1 20.5 9.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z"/>'),
  book: I('<path d="M5 4.5h9.5A3.5 3.5 0 0 1 18 8v11.5H8.5A3.5 3.5 0 0 1 5 16z"/><path d="M5 16a3.5 3.5 0 0 1 3.5-3.5H18"/>'),
  gear: I('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>'),
  monitor: I('<rect x="3.5" y="4.5" width="17" height="11.5" rx="1.5"/><path d="M9 20h6M12 16v4"/>'),
  panel: I('<rect x="3.5" y="4.5" width="17" height="15" rx="2"/><path d="M14.5 4.5v15"/>'),
  x: I('<path d="M6 6l12 12M18 6L6 18"/>'),
  chev: I('<path d="M6 9l6 6 6-6"/>'),
  right: I('<path d="M9 6l6 6-6 6"/>'),
  back: I('<path d="M15 6l-6 6 6 6"/>'),
  more: I('<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>'),
  mic: I('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>'),
  up: I('<path d="M12 19V5M6 11l6-6 6 6"/>'),
  clip: I('<path d="M19 11.5l-7 7a4.5 4.5 0 0 1-6.4-6.4l7.5-7.5a3 3 0 0 1 4.3 4.3l-7.5 7.5a1.5 1.5 0 0 1-2.2-2.2l6.8-6.8"/>'),
  eye: I('<path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="2.8"/>'),
  hand: I('<path d="M5 4l5.5 15 2.2-6.3L19 10.5z"/>'),
  grow: I('<path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7"/>'),
  full: I('<path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/>'),
  check: I('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
  file: I('<path d="M7 3.5h7l4 4V20a.5.5 0 0 1-.5.5h-10A.5.5 0 0 1 7 20z"/><path d="M14 3.5v4h4M10 12h5M10 15.5h5"/>'),
  image: I('<rect x="4" y="5" width="16" height="14" rx="2"/><circle cx="9" cy="10" r="1.5"/><path d="M4.5 17l5-4.5 3.5 3 2.5-2 4 3.5"/>'),
  download: I('<path d="M12 4v11M7 10.5l5 5 5-5M5 19.5h14"/>'),
  open: I('<path d="M14 5h5v5M19 5l-8 8M11 6H6a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1v-5"/>'),
  chat: I('<path d="M5 6a1.5 1.5 0 0 1 1.5-1.5h11A1.5 1.5 0 0 1 19 6v8.5a1.5 1.5 0 0 1-1.5 1.5H11l-4.5 3.5V16A1.5 1.5 0 0 1 5 14.5z"/>'),
  pin: I('<path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"/>'),
  edit: I('<path d="M4 20l1-4L16 5l3 3L8 19z"/>'),
  trash: I('<path d="M5 7h14M10 7V5h4v2M7 7l1 12h8l1-12"/>'),
  clock: I('<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>'),
  bots: I('<rect x="5" y="8" width="14" height="10" rx="3"/><path d="M12 8V5M9.5 12.5v1.5M14.5 12.5v1.5"/>'),
  menu: I('<path d="M4 7h16M4 12h16M4 17h16"/>'),
  bolt: I('<path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/>'),
};
const star = '<svg class="star" viewBox="0 0 24 24"><path d="M12 2l3 7 7 .6-5.3 4.7 1.6 7.2L12 17.8 5.7 21.5l1.6-7.2L2 9.6 9 9z"/></svg>';
const logo = '<svg viewBox="0 0 20 20"><rect width="20" height="20" rx="6" fill="#edeef0"/><circle cx="10" cy="6.4" r="2.1" fill="#0d0e10"/><circle cx="6.1" cy="12.9" r="2.1" fill="#0d0e10"/><circle cx="13.9" cy="12.9" r="2.1" fill="#0d0e10"/></svg>';

// --- Sample data ---
const BOTS = [
  { id: "a", name: "Anchor", title: "Chief of staff", color: "#3b82f6", shape: "waddle", primary: true, preview: "Morning briefing is ready.", state: "" },
  { id: "d", name: "Do-it-all", title: "Generalist", color: "#4cc06a", shape: "gear", preview: "Waiting for your approval", state: "needs" },
  { id: "s", name: "Scout", title: "Researcher", color: "#e64a9c", shape: "drop", preview: "Reading 14 sources…", state: "working" },
  { id: "m", name: "Muse", title: "Writer", color: "#e9a23b", shape: "cloud", preview: "Draft of Thursday's newsletter", state: "unread" },
];
const NAV = [
  ["waiting", "Waiting on you", ic.inbox, 3], ["activity", "Activity", ic.pulse], ["routines", "Routines", ic.repeat],
  ["library", "Library", ic.folder], ["memory", "Memory", ic.book],
];

// --- Shell pieces ---
function sidebar(active, rail) {
  const botRow = (b) => `<button class="bot-row ${active === "bot:" + b.id ? "active" : ""}">${av(b, 28)}
    <div class="meta"><div class="name">${b.name}${b.primary ? star : ""}</div>
    <div class="preview ${b.state === "working" ? "working" : b.state === "needs" ? "needs" : ""}">${b.preview}</div></div>
    ${b.state === "needs" ? '<span class="dot warn"></span>' : b.state === "unread" ? '<span class="dot"></span>' : ""}</button>`;
  return `<aside class="sidebar ${rail ? "rail" : ""}">
    <div class="sb-brand">${logo}<b>MegaBots</b></div>
    <button class="sb-search">${ic.search}<span>Search</span><i class="kbd" style="font-style:normal">Ctrl K</i></button>
    <div class="sb-scroll">
      ${NAV.map(([id, t, icon, n]) => `<button class="nav-item ${active === id ? "active" : ""}">${icon}<span>${t}</span>${n ? `<i class="badge" style="font-style:normal">${n}</i>` : ""}</button>`).join("")}
      <div class="rail-sep"></div>
      <div class="sb-label">Bots <button class="icon-btn" title="New Bot">${ic.plus}</button></div>
      ${BOTS.map(botRow).join("")}
      <button class="sb-more">${ic.right} Hidden Bots · 2</button>
    </div>
    <div class="sb-foot"><div class="me-avatar">R</div><span class="me-name">Rob</span><button class="icon-btn ${active === "settings" ? "on" : ""}" title="Settings">${ic.gear}</button></div>
  </aside>`;
}
const pageBar = (title, actions = "", sub = "") => `<header class="topbar"><h1>${title}</h1>${sub ? `<span class="sub">${sub}</span>` : ""}<span class="spacer"></span>${actions}</header>`;
const sel = (label) => `<span class="select">${label}${ic.chev}</span>`;

// --- Chat ---
function chatBar(b, o = {}) {
  return `<header class="topbar">
    <button class="who">${av(b, 28)}<div class="t"><div class="n">${b.name}</div><div class="s">${b.title} · ${o.status || "Idle"}</div></div></button>
    <span class="spacer"></span>
    <button class="btn ${o.screen ? "on" : "ghost"}">${ic.monitor}Screen</button>
    <button class="icon-btn ${o.details ? "on" : ""}" title="Details">${ic.panel}</button>
  </header>`;
}
const composer = (b, text) => `<div class="composer-wrap"><div class="composer">
    <div class="ta ${text ? "filled" : ""}">${text || "Message " + b.name}</div>
    <div class="foot"><button class="icon-btn sm" title="Attach">${ic.clip}</button>
      <button class="pick">Opus 5.5 ${ic.chev}</button><button class="pick">High effort ${ic.chev}</button>
      <span class="spacer"></span><button class="icon-btn sm" title="Voice typing">${ic.mic}</button><button class="send ${text ? "ready" : ""}" title="Send">${ic.up}</button></div>
  </div></div>`;
const approval = `<div class="qcard">
    <div class="tag"><span class="dot warn"></span>Needs your approval<span class="spacer"></span><span class="chip warn">Expires in 28 min</span></div>
    <h4>Send the reply to Lena about Thursday's interview</h4>
    <div class="code">To: lena@example.com
Subject: Re: Thursday interview

Hi Lena, Thursday at 10:00 works. I'll join from Mexico City…</div>
    <div class="rule">Why it asks: sending email always needs your OK.</div>
    <div class="btns"><button class="btn primary">Approve</button><button class="btn">Deny</button><button class="btn ghost">Approve all like this for 30 min</button></div>
  </div>`;
function chatBody(b, o = {}) {
  return `<div class="chat-scroll"><div class="chat-col">
    <div class="day">Today 9:02 AM</div>
    <div class="msg user">Morning. What needs me today?</div>
    <div class="msg"><p>Three things need you, in this order:</p><ul><li><b>Reply to Lena</b> about Thursday's interview. I drafted it below.</li><li><b>Sign the lease renewal.</b> The landlord wants it before the 1st.</li><li><b>Pick a venue</b> for the workshop. Scout sent two options, both fine.</li></ul><p>Everything else is moving. Scout is halfway through the market research.</p></div>
    ${approval}
    ${o.short ? "" : `<div class="msg user">Looks good. Before I approve, can you check my calendar for Thursday?</div>
    <div class="working"><span class="dots"><i></i><i></i><i></i></span>Checking Thursday's calendar…<button class="btn ghost sm">${ic.eye}Watch</button><button class="btn ghost sm">Stop</button></div>`}
  </div></div>`;
}
const chat = (b, o = {}) => `<main class="main chat ${o.narrow ? "narrow" : ""}">${chatBar(b, o)}${chatBody(b, o)}${composer(b, o.text)}</main>`;

function details(b, tab = "Overview") {
  const tabs = ["Overview", "Profile", "Settings"];
  const overview = `
    <div class="section">Computer</div>
    <div class="card computer"><div class="tile">${av(b, 26)}</div><div style="flex:1;min-width:0"><div style="font-weight:500;font-size:13.5px;display:flex;align-items:center;gap:6px"><span class="dot ok"></span>Awake</div><div class="ell" style="font-size:12.5px;color:var(--text-3)">Checking Thursday's calendar</div></div><button class="btn sm">${ic.monitor}Open</button></div>
    <div class="section">Routines <span class="spacer"></span><button class="btn ghost sm">${ic.plus}New</button></div>
    <div class="card">
      <div class="row"><div class="grow"><div class="title">Morning briefing</div><div class="sub">Weekdays at 8:00 AM · Next: tomorrow</div></div><span class="switch on"></span></div>
      <div class="row"><div class="grow"><div class="title">Triage new PRs</div><div class="sub">On event · <span class="chip">GitHub</span> <span class="chip">Slack</span></div></div><span class="switch on"></span></div>
      <div class="row"><div class="grow"><div class="title">Deadline watch</div><div class="sub">Every day at 9:00 AM · Paused</div></div><span class="switch"></span></div>
    </div>
    <div class="section">Quick actions</div>
    <div class="card">
      <div class="row" style="min-height:44px">${ic.repeat}<div class="grow title">Create a routine</div>${ic.right}</div>
      <div class="row" style="min-height:44px">${ic.bolt}<div class="grow title">Give it a job</div>${ic.right}</div>
    </div>`;
  const profile = `
    <div class="section">Lane <span class="spacer"></span><button class="btn ghost sm">${ic.edit}Edit</button></div>
    <div class="card dl">
      <div><div class="k">Owns</div><div class="v">Coordination, the morning briefing, inbox and calendar triage, and the single waiting list.</div></div>
      <div><div class="k">Does</div><div class="v">Hands work to the other Bots and checks it is done. Drafts replies for approval.</div></div>
      <div><div class="k">Doesn't</div><div class="v">Deep research, browser chores or file work. Never sends, posts or pays without a yes.</div></div>
      <div><div class="k">Reports to</div><div class="v">Rob</div></div>
    </div>
    <div class="section">Soul <span class="spacer"></span><button class="btn ghost sm">${ic.edit}Edit</button></div>
    <div class="card dl"><div><div class="v" style="color:var(--text-2)">Calm, direct chief of staff. Leads with what needs Rob, one question at a time, in plain words…</div></div></div>`;
  return `<aside class="panel">
    <div class="panel-head">${av(b, 36)}<div class="t"><div class="n">${b.name}</div><div class="s">${b.title} · Claude Code</div></div><button class="icon-btn" title="Close">${ic.x}</button></div>
    <div class="tabs">${tabs.map((t) => `<button class="${t === tab ? "on" : ""}">${t}</button>`).join("")}</div>
    <div class="panel-body">${tab === "Profile" ? profile : overview}</div>
  </aside>`;
}

function screen(b, o = {}) {
  const mine = o.mine;
  return `<aside class="screen ${mine ? "mine" : ""} ${o.big ? "big" : ""}">
    <div class="panel-head">${av(b, 24)}<div class="t"><div class="n">${b.name}'s computer</div></div>
      <span class="chip ${mine ? "info" : ""}"><span class="dot"></span>${mine ? "You're in control" : "Watching"}</span>
      ${o.phone ? "" : `<button class="icon-btn" title="${o.big ? "Dock beside the chat" : "Make it big"}">${ic.grow}</button><button class="icon-btn" title="Full screen">${ic.full}</button>`}
      <button class="icon-btn" title="Close">${ic.x}</button></div>
    <div class="screen-view"><div class="fake-desk"><div class="fake-win"><div class="fake-url">admin.example.com/sign-in</div><div class="fake-body"><div class="fake-form">Sign in<i></i><i></i><i class="b"></i></div></div></div><div class="fake-task"><span>▣ Browser</span><span>Mon Nov 16 11:50</span></div></div></div>
    <div class="screen-foot"><div class="st">${mine ? `${ic.hand}<span><b>You have the mouse and keyboard.</b> ${b.name} is paused.</span>` : `${ic.eye}<span><b>${b.name} is working.</b> Signing in to the admin console</span>`}</div>
      ${mine ? `<button class="btn accent">Give back control</button>` : `<button class="btn primary">Take control</button>`}</div>
  </aside>`;
}

// --- Pages ---
const waitRow = (b, title, sub, chips, acts) => `<div class="row" style="align-items:flex-start">${av(b, 24)}<div class="grow"><div class="title">${title}</div><div class="sub">${b.name} · ${sub}</div>${chips ? `<div style="display:flex;gap:6px;margin-top:6px;flex-wrap:wrap">${chips}</div>` : ""}</div><div class="acts">${acts}</div></div>`;
const done = `<button class="btn sm primary">Mark done</button><button class="btn sm ghost">Park</button>`;
const waiting = () => `<div class="page"><div class="col">
  <div class="section">Needs you <span class="count">3</span></div>
  <div class="card">
    ${waitRow(BOTS[0], "Send the reply to Lena about Thursday's interview", "Needs your approval", '<span class="chip warn">Expires in 28 min</span><span class="chip">Email</span>', '<button class="btn sm primary">Approve</button><button class="btn sm">Deny</button><button class="btn sm ghost">Park</button>')}
    ${waitRow(BOTS[1], "Sign the lease renewal", "Decision · Landlord needs it back before the 1st", '<span class="chip bad">Overdue</span><span class="chip">Blocking</span>', done)}
    ${waitRow(BOTS[2], "Choose the venue for the workshop", "Decision · Two options, both fine", "", done)}
  </div>
  <div class="section">Waiting on others <span class="count">1</span></div>
  <div class="card">${waitRow(BOTS[0], "Offer reply from the recruiter", "Waiting since Friday", "", '<button class="btn sm ghost">Nudge</button>')}</div>
  <div class="section">Parked <span class="count">2</span> <span class="spacer"></span><button class="btn ghost sm">Show</button></div>
</div></div>`;

const feedRow = (t, b, html, chip = "") => `<div class="row"><span class="time num">${t}</span>${av(b, 20)}<div class="grow txt">${html}</div>${chip}</div>`;
const activity = (phone) => `<div class="page"><div class="col">
  <div class="toolbar">${sel("All Bots")}<div class="seg">${["Everything", "Tasks", "Approvals", "Blocked", "Routines", "Handoffs", "Files"].map((x, i) => `<button class="${i ? "" : "on"}">${x}</button>`).join("")}</div></div>
  ${phone ? "" : `<div class="card away">${ic.clock}<div class="stat" style="flex:1"><b>While you were away</b> (since 6:40 PM yesterday)</div><div class="stat"><b>7</b> tasks done</div><div class="stat"><b>1</b> needs you</div><div class="stat"><b>$0.42</b> spent</div></div>`}
  <div class="section">Today</div>
  <div class="card feed">
    ${feedRow("9:31 AM", BOTS[1], "<b>Do-it-all</b> finished: Rename the March invoices", '<span class="chip num">$0.01</span>')}
    ${feedRow("9:28 AM", BOTS[0], "<b>Anchor</b> asked to send the reply to Lena", '<span class="chip warn">Needs your OK</span>')}
    ${feedRow("9:20 AM", BOTS[2], "<b>Scout</b> started: Market research for the workshop")}
    ${feedRow("9:02 AM", BOTS[1], "<b>You</b> denied: Push deny-me to a remote repository", '<span class="chip bad">Denied</span>')}
    ${feedRow("8:00 AM", BOTS[0], "<b>Anchor</b> ran the routine Morning briefing", '<span class="chip">Routine</span>')}
    ${feedRow("7:45 AM", BOTS[3], "<b>Muse</b> saved a file: newsletter-draft.md", '<span class="chip">File</span>')}
  </div>
  <div class="section">Yesterday</div>
  <div class="card feed">
    ${feedRow("6:12 PM", BOTS[2], "<b>Scout</b> handed off to <b>Muse</b>: Summarize the three sources")}
    ${feedRow("5:40 PM", BOTS[1], "<b>Do-it-all</b> finished: Clean up the Downloads folder", '<span class="chip num">$0.03</span>')}
  </div>
</div></div>`;

const rtRow = (name, when, last, on, chip = "") => `<div class="row"><div class="grow"><div class="title">${name} ${chip}</div><div class="sub">${when}</div></div><div class="sub" style="width:150px;margin:0">${last}</div><span class="switch ${on ? "on" : ""}"></span><button class="icon-btn sm">${ic.more}</button></div>`;
const routines = () => `<div class="page"><div class="col">
  <div class="section">${av(BOTS[0], 18)} <span style="color:var(--text-2)">Anchor</span> <span class="count">3</span></div>
  <div class="card">
    ${rtRow("Morning briefing", "Weekdays at 8:00 AM · Next: tomorrow 8:00 AM", "Ran today 8:00 AM", true)}
    ${rtRow("Inbox check", "Every day at 9:15 AM · Next: tomorrow 9:15 AM", "Ran today 9:15 AM", true, '<span class="chip warn">Urgent</span>')}
    ${rtRow("Deadline watch", "Every day at 9:00 AM · Paused", "Hasn't run yet", false)}
  </div>
  <div class="section">${av(BOTS[2], 18)} <span style="color:var(--text-2)">Scout</span> <span class="count">1</span></div>
  <div class="card">${rtRow("Weekly market scan", "Mondays at 7:00 AM · Next: Mon 7:00 AM", "Ran Nov 9", true)}</div>
</div></div>`;

const libRow = (icon, name, meta, canOpen) => `<div class="row"><div class="thumb">${icon}</div><div class="grow"><div class="title">${name}</div><div class="sub">${meta}</div></div><div class="hover-acts">${canOpen ? `<button class="icon-btn" title="Open">${ic.open}</button>` : ""}<button class="icon-btn" title="Download">${ic.download}</button><button class="icon-btn" title="Go to the chat">${ic.chat}</button></div></div>`;
const library = () => `<div class="page"><div class="col">
  <div class="toolbar"><div class="search">${ic.search}Search files</div>${sel("All Bots")}<span class="spacer"></span><div class="seg">${["All", "Docs", "Sheets", "PDFs", "Images", "Other"].map((x, i) => `<button class="${i ? "" : "on"}">${x}</button>`).join("")}</div></div>
  <div class="card">
    ${libRow(ic.file, "workshop-venues.pdf", "Scout · 214 KB · Shared by the Bot · Today 9:12 AM", true).replace('class="row"', 'class="row show-acts"')}
    ${libRow(ic.file, "newsletter-draft.md", "Muse · 6 KB · Shared by the Bot · Today 7:45 AM", true)}
    ${libRow(ic.image, "lease-page-3.png", "Do-it-all · 1.2 MB · You sent · Yesterday 4:30 PM", true)}
    ${libRow(ic.file, "march-invoices.xlsx", "Do-it-all · 48 KB · Shared by the Bot · Nov 14", false)}
    ${libRow(ic.file, "interview-notes.txt", "Anchor · 2 KB · You sent · Nov 13", false)}
  </div>
</div></div>`;

const memRow = (t, pinned) => `<div class="row" style="min-height:44px"><div class="grow" style="font-size:13.5px;line-height:1.5">${t}</div>${pinned ? `<span style="color:var(--warn);display:flex">${ic.pin}</span>` : ""}<div class="hover-acts"><button class="icon-btn sm" title="Pin">${ic.pin}</button><button class="icon-btn sm" title="Edit">${ic.edit}</button><button class="icon-btn sm" title="Delete">${ic.trash}</button></div></div>`;
const memCard = (title, sub, rows) => `<div class="card" style="margin-bottom:12px"><div class="card-head">${title}<span class="sub">${sub}</span><span class="spacer"></span><button class="icon-btn sm" title="Add a line">${ic.plus}</button></div>${rows}</div>`;
const memory = () => `<div class="page"><div class="col">
  <div class="toolbar"><div class="search" style="max-width:none">${ic.search}Search past chats and memory</div></div>
  <div class="tabs" style="margin-bottom:16px">${["Shared", "Anchor", "Do-it-all", "Scout", "Muse"].map((x, i) => `<button class="${i === 1 ? "on" : ""}">${x}</button>`).join("")}</div>
  ${memCard("Job", "What this Bot is for", memRow("Chief of staff and main Bot. Owns the morning briefing, inbox and calendar triage, and the waiting list."))}
  ${memCard("Rules", "How you want it to work", memRow("Draft things for approval. Never send, post, pay or delete on your own.", true) + memRow("Talk to Rob mainly in Slack. Keep messages short and lead with what needs him.").replace('class="row"', 'class="row show-acts"') + memRow("Do-it-all reports to you. Give it clear tasks and pass its results on."))}
  ${memCard("Work log", "Dated notes from recent work", memRow('<span class="chip num" style="margin-right:8px">Nov 16</span>Always cc Sam on invoices.') + memRow('<span class="chip num" style="margin-right:8px">Nov 14</span>Lena prefers mornings for calls.'))}
</div></div>`;

const STABS = ["General", "Notifications", "Approval rules", "House rules", "Usage", "Computer", "Logins"];
const settingsBody = () => `<h2 class="s-title">Approval rules</h2><p class="s-lead">Bots ask you before they act on the outside world. Rules let you answer ahead of time. The most specific rule wins.</p>
  <div class="card" style="margin-bottom:24px"><div class="card-head">Always asks you first<span class="sub">Can't be switched off by a rule</span></div>
    <ul class="bullets"><li>Sending emails and messages</li><li>Posting in public</li><li>Paying for anything</li><li>Going live: production deploys and publishing packages</li><li>Anything you said no to earlier in the same task</li></ul></div>
  <div class="section">Your rules <span class="count">2</span><span class="spacer"></span><button class="btn sm primary">${ic.plus}New rule</button></div>
  <div class="card" style="margin-bottom:24px">
    <div class="row wrap"><div class="grow"><div class="title">Do-it-all may push to feature branches</div><div class="sub">git push to branches that are not main · Do-it-all only</div></div><span class="chip ok">Allow</span><span class="switch on"></span><button class="icon-btn sm">${ic.more}</button></div>
    <div class="row wrap"><div class="grow"><div class="title">Ask in batches for file moves</div><div class="sub">Moving or renaming files · All Bots</div></div><span class="chip">Ask once per task</span><span class="switch on"></span><button class="icon-btn sm">${ic.more}</button></div>
  </div>
  <div class="section">Test it</div>
  <div class="card" style="padding:16px"><div class="stack-phone" style="display:flex;gap:8px;align-items:flex-end"><div class="field" style="margin:0;width:140px"><label>Bot</label>${sel("Anchor")}</div><div class="field" style="margin:0;flex:1"><label>What would it do?</label><div class="input" style="display:flex;align-items:center;color:var(--text-3)">git push origin feature</div></div><button class="btn">Test</button></div></div>`;
const settings = (phone) => phone
  ? `<div class="page"><div class="tabs">${STABS.map((x, i) => `<button class="${i === 2 ? "on" : ""}">${x}</button>`).join("")}</div>${settingsBody()}</div>`
  : `<div class="page"><div class="settings"><nav class="snav">${STABS.map((x, i) => `<button class="${i === 2 ? "on" : ""}">${x}</button>`).join("")}</nav><div>${settingsBody()}</div></div></div>`;

const usage = () => `<div class="page"><div class="settings"><nav class="snav">${STABS.map((x, i) => `<button class="${i === 4 ? "on" : ""}">${x}</button>`).join("")}</nav><div>
  <h2 class="s-title">Usage</h2><p class="s-lead">What the Bots have spent this month, and your limit.</p>
  <div style="display:grid;grid-template-columns:repeat(3,1fr);gap:12px;margin-bottom:24px">
    <div class="card" style="padding:16px"><div class="sub" style="font-size:12px;color:var(--text-3)">November so far</div><div class="big-num num" style="margin:6px 0 10px">$18.40</div><div class="meter"><i style="width:46%"></i></div><div style="font-size:12px;color:var(--text-3);margin-top:8px">46% of your $40 limit</div></div>
    <div class="card" style="padding:16px"><div style="font-size:12px;color:var(--text-3)">Tasks done</div><div class="big-num num" style="margin:6px 0 10px">212</div><div style="font-size:12px;color:var(--text-3)">31 this week</div></div>
    <div class="card" style="padding:16px"><div style="font-size:12px;color:var(--text-3)">Busiest Bot</div><div style="display:flex;align-items:center;gap:8px;margin:8px 0 10px">${av(BOTS[1], 24)}<b style="font-size:16px;font-weight:600">Do-it-all</b></div><div style="font-size:12px;color:var(--text-3)">$9.10 · 118 tasks</div></div>
  </div>
  <div class="section">By Bot</div>
  <div class="card">${[[BOTS[1], 118, "1.8M", "$9.10"], [BOTS[0], 61, "620k", "$5.20"], [BOTS[2], 24, "410k", "$3.30"], [BOTS[3], 9, "96k", "$0.80"]].map(([b, t, k, c]) => `<div class="row" style="min-height:44px">${av(b, 20)}<div class="grow title">${b.name}</div><div class="sub num" style="width:90px;text-align:right;margin:0">${t} tasks</div><div class="sub num" style="width:90px;text-align:right;margin:0">${k} tokens</div><div class="num" style="width:70px;text-align:right;font-weight:500">${c}</div></div>`).join("")}</div>
</div></div></div>`;

const newBot = () => {
  const b = { color: "#e64a9c", shape: "drop" };
  const COLORS = ["#f5f5f5", "#9a6b3f", "#e5484d", "#e8702e", "#e9a23b", "#4cc06a", "#4fb5a5", "#3b82f6", "#8b5cf6", "#e64a9c", "#7a7a7a"];
  return `<div class="backdrop"><div class="modal">
    <div class="modal-head"><h3>New Bot</h3><button class="icon-btn" title="Close">${ic.x}</button></div>
    <div class="modal-body"><div class="nb">
      <div class="nb-look">${av(b, 96)}
        <div class="nb-shapes">${Object.keys(SHAPES).map((s) => `<button class="${s === b.shape ? "on" : ""}">${av({ color: b.color, shape: s }, 30)}</button>`).join("")}</div>
        <div class="nb-colors">${COLORS.map((c) => `<button class="${c === b.color ? "on" : ""}" style="background:${c}"></button>`).join("")}</div></div>
      <div>
        <div class="field"><label>Name</label><div class="input" style="display:flex;align-items:center">Scout</div></div>
        <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px"><div class="field"><label>Title</label><div class="input" style="display:flex;align-items:center">Researcher</div></div><div class="field"><label>Runs on</label>${sel("Claude Code")}</div></div>
        <div class="field"><label>What it owns</label><div class="input" style="display:flex;align-items:center">Market research</div></div>
        <div class="field"><label>Soul</label><div class="input" style="height:72px;padding:8px 10px;line-height:1.5">You are Scout, curious and precise. Sources first, opinions second.</div><span class="hint">Personality and focus. You can change it later.</span></div>
        <div class="field" style="margin:0"><label>Starting memory</label><div class="input" style="height:52px;padding:8px 10px;line-height:1.5">- Rob prefers sources first.</div></div>
      </div></div></div>
    <div class="modal-foot"><button class="btn ghost">${ic.bolt}Let Anchor draft it</button><span class="spacer"></span><button class="btn">Cancel</button><button class="btn primary">Create Bot</button></div>
  </div></div>`;
};
const toast = (t) => `<div class="toast">${ic.check}${t}</div>`;

// --- Phone ---
const tabbar = (on) => `<nav class="tabbar">${[["bots", "Bots", ic.bots], ["waiting", "Waiting", ic.inbox, 3], ["activity", "Activity", ic.pulse], ["more", "More", ic.menu]].map(([id, t, icon, n]) => `<button class="${on === id ? "on" : ""}">${icon}${t}${n ? `<i class="badge" style="font-style:normal">${n}</i>` : ""}</button>`).join("")}</nav>`;
const pBar = (title, actions = "") => `<header class="topbar"><h1>${title}</h1><span class="spacer"></span>${actions}</header>`;
const PHONE = {
  bots: () => `${pBar("Bots", `<button class="icon-btn">${ic.search}</button><button class="icon-btn">${ic.plus}</button>`)}<div class="list">${BOTS.map((b) => `<button class="bot-row">${av(b, 40)}<div class="meta"><div class="name">${b.name}${b.primary ? star : ""}</div><div class="preview ${b.state === "working" ? "working" : b.state === "needs" ? "needs" : ""}">${b.preview}</div></div>${b.state === "needs" ? '<span class="dot warn"></span>' : b.state === "unread" ? '<span class="dot"></span>' : ""}</button>`).join("")}<button class="sb-more" style="height:44px;font-size:13px;padding:0 12px">${ic.right} Hidden Bots · 2</button></div>${tabbar("bots")}`,
  chat: () => `<header class="topbar back"><button class="icon-btn">${ic.back}</button><button class="who" style="flex:1">${av(BOTS[0], 28)}<div class="t"><div class="n">Anchor</div><div class="s">Chief of staff · Working</div></div></button><button class="icon-btn">${ic.monitor}</button><button class="icon-btn">${ic.panel}</button></header>
    <div class="chat-scroll"><div class="chat-col"><div class="day">Today 9:02 AM</div><div class="msg user">Morning. What needs me today?</div><div class="msg"><p>Three things need you. First, the reply to Lena about Thursday's interview. I drafted it below.</p></div>${approval.replace('<button class="btn ghost">Approve all like this for 30 min</button>', "").replace('class="btns"', 'class="btns" style="display:grid;grid-template-columns:1fr 1fr"')}</div></div>${composer(BOTS[0])}`,
  waiting: () => `${pBar("Waiting on you")}${waiting()}${tabbar("waiting")}`,
  activity: () => `${pBar("Activity")}${activity(true)}${tabbar("activity")}`,
  more: () => `${pBar("More")}<div class="list">${NAV.slice(2).map(([, t, icon]) => `<button class="nav-item">${icon}<span>${t}</span>${ic.right}</button>`).join("")}<button class="nav-item">${ic.gear}<span>Settings</span>${ic.right}</button><div style="display:flex;align-items:center;gap:12px;padding:16px 12px;margin-top:8px;border-top:1px solid var(--line)"><div class="me-avatar" style="width:36px;height:36px">R</div><div><div style="font-weight:500">Rob</div><div style="font-size:12.5px;color:var(--text-3)">MegaBots on your own server</div></div></div></div>${tabbar("more")}`,
  settings: () => `<header class="topbar back"><button class="icon-btn">${ic.back}</button><h1>Settings</h1></header>${settings(true)}`,
  screen: () => screen(BOTS[0], { big: true, mine: true, phone: true }),
  library: () => `<header class="topbar back"><button class="icon-btn">${ic.back}</button><h1>Library</h1></header>${library()}`,
};

// --- Screens ---
const A = BOTS[0];
const SCREENS = {
  chat: () => sidebar("bot:a") + chat(A, { status: "Working" }),
  "chat-details": () => sidebar("bot:a") + chat(A, { status: "Working", details: true }) + details(A),
  "chat-profile": () => sidebar("bot:a") + chat(A, { status: "Working", details: true }) + details(A, "Profile"),
  "chat-screen": () => sidebar("bot:a", true) + chat(A, { status: "Working", screen: true, narrow: true, short: true }) + screen(A),
  "screen-control": () => sidebar("bot:a", true) + chat(A, { screen: true, narrow: true }) + screen(A, { big: true, mine: true }),
  waiting: () => sidebar("waiting") + `<main class="main">${pageBar("Waiting on you", "", "3 need you")}${waiting()}</main>`,
  activity: () => sidebar("activity") + `<main class="main">${pageBar("Activity")}${activity()}</main>`,
  routines: () => sidebar("routines") + `<main class="main">${pageBar("Routines", `<button class="btn">Templates</button><button class="btn primary">${ic.plus}New routine</button>`)}${routines()}</main>` + toast("Routine created"),
  library: () => sidebar("library") + `<main class="main">${pageBar("Library", "", "5 files")}${library()}</main>`,
  memory: () => sidebar("memory") + `<main class="main">${pageBar("Memory")}${memory()}</main>`,
  settings: () => sidebar("settings") + `<main class="main">${pageBar("Settings")}${settings()}</main>`,
  usage: () => sidebar("settings") + `<main class="main">${pageBar("Settings")}${usage()}</main>`,
  "new-bot": () => sidebar("bot:a") + chat(A, { status: "Idle" }) + newBot(),
};

const q = new URLSearchParams(location.search);
const s = q.get("s") || "chat";
if (q.get("phone")) {
  document.body.classList.add("phone");
  document.body.innerHTML = `<div class="app">${(PHONE[s] || PHONE.bots)()}</div>`;
} else {
  document.body.innerHTML = `<div class="app">${(SCREENS[s] || SCREENS.chat)()}</div>`;
}
window.__screens = { desktop: Object.keys(SCREENS), phone: Object.keys(PHONE) };
