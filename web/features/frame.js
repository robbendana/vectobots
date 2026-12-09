// The frame around the pages: the Chats list (five Bots and "All Bots"), the folding chat sections with a Recent list, and the spend and plan lines.
// It decorates what the left column already draws; it does not draw chats, Bots or pages itself.
(() => {
  "use strict";
  const { esc } = MB;
  const $ = (id) => document.getElementById(id);
  const wide = matchMedia("(min-width: 761px)");
  const box = $("wall-box"), newBtn = $("new-btn");
  if (!box || !newBtn) return;

  // ---- the Chats list: the Bots' own cells, in the left column ---------------------------------------------
  // The main Bot first, then the ones that need you, then the rest in the app's own order; at most FIVE show, and the open chat's Bot always
  // does. Every other Bot is behind one quiet "All Bots" row, which opens a searchable picker (hidden Bots are in it too).
  const app0 = document.querySelector(".app");
  const shownBots = () => (app0?.classList.contains("rail") && wide.matches ? 3 : 5); // the thin strip shows three, like the other kinds, so the sections below them are in reach
  const all = document.createElement("button");
  all.type = "button";
  all.id = "bots-all";
  all.className = "bots-all";
  all.hidden = true;
  box.after(all);
  const botCells = () => [...box.querySelectorAll("#primary-bot, #bot-list > .cell")].filter((c) => !c.hidden);
  // This runs on every Bot event: write only what changed (a write of the same value makes the browser measure the whole bar again).
  const put = (el, n, v) => { if (el.getAttribute(n) !== v) el.setAttribute(n, v); };
  function fold() {
    const cells = botCells();
    const open = cells.find((c) => c.classList.contains("active"));
    const need = (c) => c.classList.contains("s-needs") || c.classList.contains("s-failed");
    const main = cells.filter((c) => c.id === "primary-bot");
    const rest = cells.filter((c) => c.id !== "primary-bot");
    const pick = new Set([...main, ...rest.filter(need), ...rest.filter((c) => !need(c))].slice(0, shownBots()));
    if (open && !pick.has(open)) { const last = [...pick].pop(); pick.delete(last); pick.add(open); }
    cells.forEach((c) => { const want = !pick.has(c); if (c.hasAttribute("data-fold") !== want) want ? c.setAttribute("data-fold", "") : c.removeAttribute("data-fold"); });
    const total = MB.bots().length, more = total - pick.size;
    all.hidden = more <= 0;
    const html = `<span>All Bots</span><span class="ba-n">${app0?.classList.contains("rail") && wide.matches ? `+${more}` : total}</span><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>`;
    if (all._h !== html) { all._h = html; all.innerHTML = html; }
    put(all, "aria-label", `All Bots, ${total}`);
  }
  if (app0) new MutationObserver(() => fold()).observe(app0, { attributes: true, attributeFilter: ["class"] });
  function pickAll() {
    const list = MB.bots();
    if (!list.length) return;
    const rank = (b) => (MB.botState(b) === "needs" ? 0 : b.primary ? 1 : MB.botState(b) === "working" ? 2 : 3);
    const vis = list.filter((b) => !b.hidden).sort((a, b) => rank(a) - rank(b)), hid = list.filter((b) => b.hidden);
    const tile = (b) => `<button type="button" class="pk-tile" data-pk="${esc(b.id)}" data-name="${esc(b.name.toLowerCase())}"><span class="pk-face">${MB.avatarP(b, 34)}</span><b>${esc(b.name)}</b></button>`;
    const body = `<div class="pk-search"><input type="search" class="k-field" placeholder="Search Bots" aria-label="Search Bots" autocomplete="off"></div>
      <div class="pk-scroll"><div class="pk-grid">${vis.map(tile).join("")}</div>${hid.length ? `<div class="pk-sub">Archived Bots</div><div class="pk-grid">${hid.map(tile).join("")}</div>` : ""}<p class="pk-none" hidden>No Bot has that name.</p></div>`;
    const el = MB.dialog({ title: `All Bots · ${list.length}`, body, actions: [{ label: "Close" }] });
    const input = el.querySelector("input");
    input.addEventListener("input", () => {
      const q = input.value.trim().toLowerCase();
      let any = false;
      el.querySelectorAll(".pk-tile").forEach((t) => { const ok = !q || t.dataset.name.includes(q); t.hidden = !ok; any ||= ok; });
      el.querySelector(".pk-none").hidden = any;
    });
    el.addEventListener("click", (e) => {
      const t = e.target.closest("[data-pk]");
      if (!t) return;
      el.querySelector("[data-a]")?.click();
      MB.openBot(t.dataset.pk);
    });
    input.focus();
  }
  all.addEventListener("click", pickAll);
  MB.pickBot = pickAll; // "New chat" in the plus menu: choose a Bot to chat with

  // ---- chat sections: fold, count, dot, and a Recent list when all are folded ---------------
  const SECS = ["gc-side", "hd-side", "rm-side"];
  const NEW_WORDS = { "gc-side": "New Group chat", "hd-side": "New Huddle", "rm-side": "New Sprint" };
  const recent = $("sb-recent");
  const chatsLabel = box.parentElement?.querySelector(":scope > .sb-label");
  const FKEY = "vb-fold";
  const folds = (() => { try { return JSON.parse(localStorage.getItem(FKEY) || "{}") || {}; } catch { return {}; } })();
  const save = () => { try { localStorage.setItem(FKEY, JSON.stringify(folds)); } catch { /* private window */ } };
  function decorate() {
    fold();
    for (const id of SECS) {
      const host = $(id), label = host?.querySelector(".rm-label");
      if (!label) continue;
      const rows = host.querySelectorAll(".room-row");
      const need = host.querySelector(".room-row.s-needs, .gc-unread, .rm-unread, .hd-dot");
      put(label, "data-n", String(rows.length));
      const eb = label.querySelector(".eyebrow");
      if (eb) put(eb, "data-n", String(rows.length));
      label.toggleAttribute("data-need", !!need);
      // A section with nothing in it is one quiet row that makes the first one ("New Group chat"), not a header with a zero.
      const empty = rows.length === 0, plus = label.querySelector("button");
      host.classList.toggle("is-empty", empty && !!plus);
      if (plus && !plus.querySelector(".sec-new-t")) plus.insertAdjacentHTML("beforeend", `<span class="sec-new-t">${NEW_WORDS[id]}</span>`);
      if (empty && plus) { label.classList.remove("is-foldable"); if (eb) { eb.removeAttribute("role"); eb.removeAttribute("tabindex"); eb.removeAttribute("aria-expanded"); eb.removeAttribute("aria-label"); } host.classList.remove("folded"); continue; }
      label.classList.add("is-foldable");
      const folded = !!folds[id];
      if (eb) {
        put(eb, "role", "button");
        put(eb, "aria-label", `${eb.textContent.trim() || id}, ${rows.length}${need ? MB.t(", needs you") : ""}`);
        put(eb, "tabindex", "0");
        put(eb, "aria-expanded", String(!folded));
      }
      host.classList.toggle("folded", folded);
      if (id === "hd-side" && !label.querySelector("button")) label.insertAdjacentHTML("beforeend", '<button type="button" class="icon-btn sm" data-hd="new" title="New Huddle" aria-label="New Huddle"><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg></button>');
    }
    // The Chats title folds its list the same way (Rob, Nov 21 2026): one chevron, one count, a dot when a folded list holds a Bot that needs him.
    if (chatsLabel) {
      const n = MB.bots().filter((b) => !b.hidden).length, folded = !!folds.chats && n > 0;
      const need = folded && !!box.querySelector(".s-needs, .s-failed");
      const eb = chatsLabel.querySelector(".eyebrow");
      chatsLabel.classList.add("is-foldable");
      if (eb) {
        put(eb, "data-n", String(n));
        put(eb, "role", "button");
        put(eb, "tabindex", "0");
        put(eb, "aria-expanded", String(!folded));
        put(eb, "aria-label", `Chats, ${n}${need ? MB.t(", needs you") : ""}`);
      }
      chatsLabel.classList.toggle("folded", folded);
      chatsLabel.toggleAttribute("data-need", need);
    }
    paintRecent();
  }
  function paintRecent() {
    const hosts = SECS.map($).filter((h) => h && !h.hidden && h.querySelector(".rm-label"));
    const allFolded = hosts.length > 0 && hosts.every((h) => h.classList.contains("folded"));
    const rows = allFolded ? hosts.flatMap((h) => [...h.querySelectorAll(".room-row")]) : [];
    const need = (r) => (r.classList.contains("s-needs") || r.querySelector(".gc-unread, .rm-unread, .hd-dot") ? 0 : 1);
    rows.sort((a, b) => need(a) - need(b) || Number(b.dataset.t || 0) - Number(a.dataset.t || 0));
    const top = rows.slice(0, 8);
    recent.hidden = !top.length;
    const key = top.map((r) => r.outerHTML).join("");
    if (recent._k === key) { recent.querySelectorAll(".rc-slot").forEach((sl, i) => { sl._src = top[i]; }); return; } // same rows: point them at the current nodes
    recent._k = key;
    recent.innerHTML = top.length ? `<div class="rm-label static"><span class="eyebrow">Recent</span></div><div class="rm-wall">${top.map((r, i) => `<div class="rc-slot" data-i="${i}"></div>`).join("")}</div>` : "";
    recent.querySelectorAll(".rc-slot").forEach((s, i) => { const c = top[i].cloneNode(true); c.removeAttribute("data-fk");
      // The copy's face pictures must not share ids with the originals: those sit in the folded sections (display none), and a clip that points into a hidden copy is dropped, so the face band ran past its rounded body.
      const ids = [...c.querySelectorAll("[id]")].map((e) => e.id);
      ids.forEach((id) => { const e = c.querySelector(`[id="${id}"]`); if (e) e.id = `${id}-rc`; });
      if (ids.length) c.querySelectorAll("*").forEach((e) => { for (const a of ["clip-path", "mask", "filter", "fill", "stroke"]) { const v = e.getAttribute(a); if (v && v.includes("url(#")) e.setAttribute(a, v.replace(/url\(#([^)]+)\)/g, (m, id) => (ids.includes(id) ? `url(#${id}-rc)` : m))); } }); c.classList.remove("on", "active"); s.append(c); s._src = top[i]; });
  }
  recent?.addEventListener("click", (e) => {
    const slot = e.target.closest(".rc-slot");
    if (!slot?._src) return;
    e.preventDefault();
    slot._src.click();
  });
  const flipChats = () => { folds.chats = !folds.chats; save(); decorate(); };
  chatsLabel?.addEventListener("click", (e) => { if (!e.target.closest("button")) flipChats(); });
  chatsLabel?.addEventListener("keydown", (e) => { if ((e.key === "Enter" || e.key === " ") && e.target.closest?.(".eyebrow[role='button']")) { e.preventDefault(); flipChats(); } });
  document.addEventListener("click", (e) => {
    const label = e.target.closest(".rm-label");
    if (!label || e.target.closest("button") || label.classList.contains("static")) return;
    const host = label.closest(".rm-side");
    if (!host || !SECS.includes(host.id) || host.classList.contains("is-empty")) return;
    folds[host.id] = !folds[host.id];
    save();
    decorate();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    const eb = e.target.closest?.(".rm-label > .eyebrow[role='button']"), label = eb?.closest(".rm-label");
    if (label && !label.classList.contains("static")) { e.preventDefault(); label.click(); }
  });
  const obs = new MutationObserver(decorate);
  for (const id of SECS) { const h = $(id); if (h) obs.observe(h, { childList: true, subtree: false }); }

  // ---- spend and plan lines -----------------------------------------------------------------
  const PLAN = { claude: "Claude plan", codex: "ChatGPT plan", agy: "Gemini plan" };
  const S = { usage: null, lim: null };
  const NEAR = 0.8; // the share of the monthly limit from which the left column shows the spend line
  const money = (x) => `$${x >= 100 ? Math.round(x) : x.toFixed(2).replace(/\.00$/, "")}`;
  const resetsWord = (ms) => (MB.zone.daysAgo(ms) === 0 ? `resets ${MB.zone.clock(ms)}` : `resets ${MB.zone.fmt({ weekday: "short" }, ms)} ${MB.zone.clock(ms)}`);
  const windowLine = (w) => {
    const name = w.key === "five_hour" ? "5 hours" : "Week";
    if (w.resetsAt && w.resetsAt < Date.now()) return `${name}: reset since the last reading`;
    return `${name}: ${Math.max(0, Math.round((1 - w.used) * 100))}% left${w.resetsAt ? `, ${resetsWord(w.resetsAt)}` : ""}`;
  };
  function spendHtml(compact) {
    const u = S.usage;
    if (!u) return "";
    const spent = typeof u.spentUsd === "number" ? u.spentUsd : 0, limit = typeof u.limitUsd === "number" ? u.limitUsd : 0;
    const head = limit > 0
      ? `<span class="sp-head"><b>${esc(money(spent))}</b> of ${esc(money(limit))} API spend this month</span><span class="sp-bar"><i style="width:${Math.min(100, Math.round((spent / limit) * 100))}%"></i></span>`
      : `<span class="sp-head"><b>${esc(money(spent))}</b> API spend this month</span>`;
    if (compact) { // the left column: nothing until 80% of the monthly limit is spent (Rob, Nov 21 2026), then one line ("$152 of $190" and the bar). Costs has its own row above; plan names are not shown here, their numbers are only as fresh as the last run.
      if (!(limit > 0) || spent / limit < NEAR) return "";
      return `<span class="sp-one"><span class="sp-head"><b>${esc(money(spent))}</b> of ${esc(money(limit))} this month</span><span class="sp-bar"><i style="width:${Math.min(100, Math.round((spent / limit) * 100))}%"></i></span></span>`;
    }
    const plans = (u.plans || []).map((p) => {
      const acct = (S.lim?.accounts || []).find((a) => a.harness === p.harness && a.billing === "subscription");
      const ws = (acct?.windows || []).filter((w) => typeof w.used === "number");
      // ChatGPT plans that send no 5-hour window (Pro plans, per OpenAI) say so, rather than looking unread.
      const none = p.harness === "codex" && ws.length && !ws.some((w) => w.key === "five_hour") ? "<span>5 hours: no limit reported on this plan</span>" : "";
      const lines = ws.length ? none + ws.map((w) => `<span>${esc(windowLine(w))}</span>`).join("") : "<span>Limit not reported yet</span>";
      const t = acct?.readAt, when = !t ? "" : MB.zone.daysAgo(t) === 0 ? MB.zone.clock(t) : `${MB.zone.fmt({ weekday: "short" }, t)} ${MB.zone.clock(t)}`;
      return `<span class="sp-plan"><b>${esc(PLAN[p.harness] || p.label)}</b>${lines}${when ? `<span class="sp-asof">Updated ${esc(when)}</span>` : ""}</span>`;
    }).join("");
    return `${head}${plans}`;
  }
  const slots = new Set();
  function paintSpend() {
    const full = spendHtml(false), one = spendHtml(true);
    for (const el of slots) if (el.isConnected) { const html = el._one ? one : full; if (el._h !== html) { el._h = html; el.innerHTML = html; el.hidden = !html; } } else slots.delete(el);
  }
  // A button that opens Costs: in the left column on a laptop, and at the top of the phone's More page.
  MB.spendMount = (el, more) => {
    el.classList.add("sb-spend");
    el.setAttribute("title", "Open Costs");
    if (more) el.dataset.more = "activity";
    el._one = !more;
    slots.add(el);
    paintSpend();
  };
  const sidebarSlot = document.createElement("button");
  sidebarSlot.type = "button";
  sidebarSlot.addEventListener("click", () => MB.openView("activity"));
  $("sb-spend").append(sidebarSlot);
  MB.spendMount(sidebarSlot, false);
  async function loadSpend() {
    try { S.usage = await MB.api("GET", `/api/usage?offset=${MB.work.tzMinutes()}`); } catch { /* keep the last reading */ }
    try { S.lim = await MB.api("GET", "/api/limits"); } catch { /* no meter on this server */ }
    paintSpend();
    MB.refreshLimits();
  }
  // Ask the server for a fresh plan reading when the shown one is old (the page opened, the tab came back). The server checks in
  // the background and says so when done (the "limits" event); asking again within a minute does nothing.
  let askedAt = 0;
  MB.refreshLimits = (force) => {
    const subs = (S.lim?.accounts || []).filter((a) => a.billing === "subscription");
    const stale = force || !subs.length || subs.some((a) => !a.readAt || Date.now() - a.readAt > 6 * 60000); // the server itself looks every 5 minutes
    if (document.hidden || !stale || Date.now() - askedAt < 60000) return;
    askedAt = Date.now();
    MB.api("POST", "/api/limits/check").then((r) => { if (r?.accounts) { S.lim = r; paintSpend(); } }).catch(() => {});
  };
  document.addEventListener("visibilitychange", () => { if (!document.hidden) MB.refreshLimits(); });
  MB.on("limits", loadSpend);
  MB.on("usage", loadSpend);
  setInterval(loadSpend, 120000);
  loadSpend();

  MB.sidebarPart(decorate);
  decorate();
})();

// ---- the thin strip (laptop): one logo for Group chats, one for Huddles, one for Sprints, each with its count -----------------------
// The open menu is untouched. In the thin strip the three old lists are hidden and each kind (when there is at least one) is one icon: the number of chats
// of that kind, a dot when one needs you, a ring when the open chat is one of them. A click opens a small list beside the strip with every one; a kind with
// a single chat opens it straight away. Opening a chat clicks the real row, so opening, unread and pins stay in one place.
(() => {
  "use strict";
  const { esc } = MB;
  const app = document.querySelector(".app"), scroll = document.querySelector(".sb-scroll"), lower = document.querySelector(".sb-lower");
  if (!app || !scroll || !lower) return;
  const sv = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  // The same drawings as the Start tiles (Huddle: people, Sprint: bolt); a Group chat is two speech bubbles.
  const LOGO = {
    group: sv('<path d="M3.5 5.5h10v7H8l-2.5 2.5v-2.5h-2z"/><path d="M10.5 12.5v2h5.5l2.5 2.5v-2.5h2v-7h-5"/>'),
    huddle: sv('<circle cx="9" cy="9" r="3"/><circle cx="16.5" cy="10.5" r="2.5"/><path d="M3.5 19c.5-3 2.7-4.5 5.5-4.5s5 1.5 5.5 4.5M15 15c2.5-.2 4.5.8 5.5 3.5"/>'),
    sprint: sv('<path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/>'),
  };
  const KINDS = [
    { key: "group", host: "gc-side", att: "gid", word: () => MB.t("Group chats"), label: (n) => MB.t("Group chats, {0}", n) },
    { key: "huddle", host: "hd-side", att: "hid", word: () => MB.t("Huddles"), label: (n) => MB.t("Huddles, {0}", n) },
    { key: "sprint", host: "rm-side", att: "rid", word: () => MB.t("Sprints"), label: (n) => MB.t("Sprints, {0}", n) },
  ];
  // Two letters tell same-kind items apart in the list: the first letters of the first two words, or the first two letters of a single word.
  const first = (s) => {
    const w = String(s || "").trim().split(/\s+/).filter(Boolean), L = (x) => Array.from(x), long = w.filter((x) => L(x).length > 1);
    return (long.length > 1 ? L(long[0])[0] + L(long[1])[0] : L(w[0] || "?").slice(0, 2).join("")).toLocaleUpperCase();
  };
  const num = (v) => { const n = Number(v); return Number.isFinite(n) ? n : 0; };

  function icon(k, it) { // the small picture of one chat, in the list
    if (k === "group") {
      const faces = it.ms.map((id) => MB.bot(id)).filter(Boolean).map((b) => MB.avatarP(b, 20, { identity: true })).reverse();
      const extra = Math.max(0, it.n - faces.length);
      return `<span class="rl-ic rl-group">${faces.join("")}${extra ? `<i class="rl-plus">+${extra}</i>` : ""}</span>`;
    }
    if (k === "huddle") return `<span class="rl-ic rl-huddle" style="--c:${esc(it.color || "var(--line-3)")}"><b>${esc(first(it.name))}</b></span>`;
    const p = Math.max(0, Math.min(1, it.p)), C = 2 * Math.PI * 15;
    return `<span class="rl-ic rl-sprint"><svg viewBox="0 0 36 36" aria-hidden="true"><circle class="rl-trk" cx="18" cy="18" r="15"/>${p > 0 ? `<circle class="rl-prg" cx="18" cy="18" r="15" stroke-dasharray="${(C * p).toFixed(1)} ${C.toFixed(1)}" transform="rotate(-90 18 18)"/>` : ""}</svg><b>${esc(first(it.name))}</b></span>`;
  }
  const label = (it) => `${it.name}${it.need ? MB.t(", needs you") : ""}`;
  const dot = '<i class="rl-dot" aria-hidden="true"></i>';
  const itemBtn = (k, it) => `<button type="button" role="menuitem" class="rl-fi${it.on ? " on" : ""}" data-rl="${k}" data-id="${esc(it.id)}" data-name="${esc(it.name)}" aria-label="${esc(label(it))}"${it.on ? ' aria-current="true"' : ""}>${icon(k, it)}<span class="rl-fn">${esc(it.name)}</span>${it.need ? dot : ""}</button>`;

  function read(def) {
    return [...document.querySelectorAll(`#${def.host} .room-row[data-${def.att}]`)].map((row) => ({
      row, id: row.dataset[def.att], name: row.getAttribute("title") || row.querySelector(".name")?.textContent || "", t: num(row.dataset.t), on: row.classList.contains("on"),
      need: row.matches(".s-needs, .s-failed") || !!row.querySelector(".gc-unread, .rm-unread, .hd-dot"),
      ms: (row.dataset.ms || "").split(",").filter(Boolean), n: num(row.dataset.n), p: num(row.dataset.p), color: row.style.getPropertyValue("--c").trim(),
    }));
  }

  const rail = document.createElement("div");
  rail.className = "rail-lists";
  rail.id = "rail-lists";
  lower.after(rail);
  let flyKind = null, fly = null, lastKey = "";
  const data = {};

  function paint() {
    const kinds = KINDS.map((def) => ({ def, all: read(def) })).filter((s) => s.all.length);
    for (const d of KINDS) data[d.key] = [];
    for (const s of kinds) data[s.def.key] = s.all;
    const html = kinds.map(({ def, all }) => {
      const on = all.some((x) => x.on), need = all.some((x) => x.need), name = def.label(all.length) + (need ? MB.t(", needs you") : "");
      return `<button type="button" class="rl-kind${on ? " on" : ""}" data-kind="${def.key}" aria-haspopup="menu" aria-expanded="${flyKind === def.key}" aria-label="${esc(name)}" data-name="${esc(name)}"><span class="rl-tile">${LOGO[def.key]}</span><i class="rl-badge">${all.length}</i>${need ? dot : ""}</button>`;
    }).join("");
    if (html === lastKey) return;
    lastKey = html;
    const fk = rail.contains(document.activeElement) ? document.activeElement.dataset.kind : null;
    rail.innerHTML = html;
    rail.hidden = !html;
    if (fk) rail.querySelector(`[data-kind="${fk}"]`)?.focus({ preventScroll: true });
    if (fly) { if (data[flyKind]?.length > 1) fillFly(); else closeFly(); }
  }

  // ---- the list beside the strip: every chat of that kind, with its picture, name and dot ------------------------------------
  function fillFly() {
    const all = [...data[flyKind]].sort((a, b) => b.t - a.t);
    fly.innerHTML = `<div class="rl-fh">${esc(KINDS.find((d) => d.key === flyKind).word())}</div>` + all.map((it) => itemBtn(flyKind, it)).join("");
  }
  function closeFly(back) {
    if (!fly) return;
    const btn = rail.querySelector(`[data-kind="${flyKind}"]`);
    fly.remove(); fly = null;
    btn?.setAttribute("aria-expanded", "false");
    flyKind = null;
    if (back) btn?.focus();
  }
  function place() { // beside the icon, kept on screen; follows it when the strip scrolls
    const btn = rail.querySelector(`[data-kind="${flyKind}"]`);
    if (!fly || !btn) return;
    const r = btn.getBoundingClientRect(), h = fly.offsetHeight;
    fly.style.left = `${Math.round(document.getElementById("sidebar")?.getBoundingClientRect().right ?? r.right) + 6}px`;
    fly.style.top = `${Math.max(8, Math.min(r.top, innerHeight - h - 8))}px`;
  }
  function openFly(kind, btn) {
    closeFly();
    flyKind = kind;
    fly = document.createElement("div");
    fly.className = "rl-fly";
    fly.setAttribute("role", "menu");
    fly.setAttribute("aria-label", KINDS.find((d) => d.key === kind).word());
    fillFly();
    document.body.appendChild(fly);
    btn.setAttribute("aria-expanded", "true");
    place();
    fly.querySelector(".rl-fi.on, .rl-fi")?.focus({ preventScroll: true });
  }
  rail.addEventListener("click", (e) => {
    const k = e.target.closest("[data-kind]");
    if (!k) return;
    e.preventDefault();
    const kind = k.dataset.kind, list = data[kind] || [];
    if (list.length === 1) { closeFly(); list[0].row.click(); return; }
    if (flyKind === kind) closeFly(); else openFly(kind, k);
  });
  function pickItem(b) {
    const it = data[b.dataset.rl]?.find((x) => x.id === b.dataset.id);
    closeFly();
    it?.row.click();
  }
  document.addEventListener("click", (e) => {
    if (!fly) return;
    const b = e.target.closest?.(".rl-fi");
    if (b && fly.contains(b)) return void pickItem(b);
    if (!fly.contains(e.target) && !e.target.closest?.("[data-kind]")) closeFly();
  });
  document.addEventListener("keydown", (e) => {
    if (!fly) return;
    const items = [...fly.querySelectorAll(".rl-fi")], i = items.indexOf(document.activeElement);
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeFly(true); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus(); }
    else if (e.key === "Home") { e.preventDefault(); items[0]?.focus(); }
    else if (e.key === "End") { e.preventDefault(); items[items.length - 1]?.focus(); }
    else if (e.key === "Tab") closeFly();
  }, true);
  scroll.addEventListener("scroll", place, { passive: true });
  addEventListener("resize", () => closeFly());

  let q = false;
  const ask = () => { if (!q) { q = true; requestAnimationFrame(() => { q = false; paint(); }); } };
  for (const d of KINDS) { const h = document.getElementById(d.host); if (h) new MutationObserver(ask).observe(h, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] }); }
  new MutationObserver(() => { if (!app.classList.contains("rail")) closeFly(); }).observe(app, { attributes: true, attributeFilter: ["class"] });
  MB.sidebarPart(ask);
  paint();
})();
