// MegaBots feature: Group chats. One chat with 2 to 6 Bots; everyone sees everything. This file draws the Group chats list on the Bots
// screen (after the Bot wall), the New Group chat window and the Group chat page. The page reuses the Bot chat's bubbles, faces and
// message box classes. All state lives on the server (/api/groups). The page reloads on the live event { type: "group", groupId }.
(() => {
  "use strict";
  const { esc } = MB;

  const S = {
    list: [], off: false,
    id: null, page: null, missing: false,
    sel: new Set(), // faces tapped under the box: who you are asking (any of the Bots in the chat)
    at: null, // the open @ list: { from, q, i } while the person types "@"
    full: new Set(), // clipped messages opened with "Read more"
    sending: false, busy: false, notice: "", flowBusy: false, menu: false, mmenu: null, proposed: null, // proposed: { name, botId } after "Make it a Sprint"
  };
  let host = null, dlg = null;
  const html = { head: "", pins: "", banner: "", thread: "", faces: "", at: "", flow: "", side: "" };
  const timers = {};
  const soon = (key, fn, ms = 200) => { clearTimeout(timers[key]); timers[key] = setTimeout(fn, ms); };
  const fail = (err) => MB.toast(MB.plain(err?.message) || "That didn't work. Try again.", { kind: "error" });

  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I = {
    plus: ic('<path d="M12 5v14M5 12h14"/>'),
    back: ic('<path d="M15 6l-6 6 6 6"/>'),
    up: ic('<path d="M12 19V5M6 11l6-6 6 6"/>'),
    mic: ic('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>'),
    x: ic('<path d="M6 6l12 12M18 6L6 18"/>'),
    down: ic('<path d="M6 9l6 6 6-6"/>'),
    dots: ic('<circle cx="5.5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18.5" cy="12" r="1.2"/>'),
  };

  const ms = (t) => (!t ? 0 : t < 1e12 ? t * 1000 : t);
  const botOf = (id) => MB.bot(id) || null;
  const nameOf = (id, fallback) => botOf(id)?.name || fallback || "A Bot";
  const face = (id, size) => { const b = botOf(id); return b ? MB.avatarP(b, size, { identity: true }) : `<span class="gc-noface" style="width:${size}px;height:${size}px"></span>`; };
  const live = () => S.list.filter((g) => g.status !== "archived");
  const idFromHash = () => { const m = location.hash.match(/^#view=group&id=([\w-]+)/); return m ? decodeURIComponent(m[1]) : null; };
  const ids = (g) => [g.leadId, ...(g.members || []).filter((m) => m !== g.leadId)].filter(Boolean);
  function stack(list, size = 24, max = 4) {
    const shown = list.slice(0, max), extra = Math.max(0, list.length - max);
    return `<span class="hd-stack gc-stack" style="--s:${size}px">${shown.map((id) => face(id, size)).join("")}${extra ? `<i class="hd-extra">+${extra}</i>` : ""}</span>`;
  }

  // ---- data ---------------------------------------------------------------------------
  async function loadList() {
    try {
      const list = await MB.api("GET", "/api/groups");
      S.list = Array.isArray(list) ? list : []; S.off = false;
    } catch (err) { S.list = []; S.off = err.status === 404; }
    paintSide();
    loadVc();
  }
  // A VectoCode project's team chat lives in VectoCode only: here its row is a link to the project, not a second copy of the chat.
  async function loadVc() {
    try {
      const r = await MB.api("GET", "/api/vc/projects");
      const m = {};
      for (const p of (r && r.projects) || []) if (p.group_id) m[p.group_id] = p.id;
      if (JSON.stringify(m) !== JSON.stringify(S.vc || {})) { S.vc = m; html.side = null; paintSide(); }
    } catch { /* VectoCode not here: the rows stay normal group rows */ }
  }
  let pageSeq = 0;
  async function loadPage() {
    const id = S.id;
    if (!id) return;
    const seq = ++pageSeq;
    try {
      const page = await MB.api("GET", `/api/groups/${encodeURIComponent(id)}`);
      if (id !== S.id || seq !== pageSeq) return;
      S.page = page; S.missing = false;
    } catch (err) {
      if (id !== S.id || seq !== pageSeq) return;
      if (err.status === 404) S.missing = true; else console.error(err);
    }
    paint();
  }
  const reload = () => soon("list", loadList, 150);

  // ---- the Bots screen: Group chats after the Bot wall --------------------------------------
  function lastLine(g) {
    if (g.status === "paused") return g.stopReason === "cap" ? "Paused: daily cap" : "Paused";
    return MB.plainSrc((MB.quote ? MB.quote.split(MB.attach.plain(g.lastText)).rest : MB.attach.plain(g.lastText)) || "", true) || `${g.leadName || nameOf(g.leadId, "The lead")} leads`;
  }
  // Each face picture gets new ids on every draw, so lists are compared with those ids made equal: a Bot event that changes nothing here leaves the list alone.
  const same = (h) => h.replace(/\bfb\d+\b/g, "fb");
  function paintSide() {
    const el = document.getElementById("gc-side");
    if (!el) return;
    el.hidden = S.off;
    if (S.off) return;
    const rows = live().sort((a, b) => (MB.pins ? MB.pins.rank("group", a.id) - MB.pins.rank("group", b.id) : 0) || ms(b.updatedAt) - ms(a.updatedAt));
    const out = `<div class="rm-label"><span class="eyebrow">Group chats</span><button type="button" class="icon-btn sm" data-gc="new" data-fk="gc-new-top" title="New Group chat" aria-label="New Group chat">${I.plus}</button></div><div class="rm-wall">${rows.map((g, i) => {
      const on = MB.state.view === "group" && S.id === g.id, lead = botOf(g.leadId);
      return `<button type="button" class="bot-row cell wide room-row hd-row gc-row ${on ? "on active" : ""}" data-gid="${esc(g.id)}" data-t="${ms(g.updatedAt)}" data-fk="gid-${esc(g.id)}" data-ms="${esc((ids(g).length > 2 ? [ids(g)[0], ids(g)[ids(g).length - 1]] : ids(g)).join(","))}" data-n="${ids(g).length}" style="--c:${esc(lead?.color || "#9aa0aa")};--i:${i}" title="${esc(g.name)}">${stack(ids(g), 28, 1)}
        <span class="meta"><span class="name"><span class="ell">${MB.u(g.name)}</span>${S.vc && S.vc[g.id] ? `<span class="gc-vclink mb-sub" title="VectoCode">&lt;/&gt;</span>` : ""}</span><span class="preview">${g.unread > 0 ? `<i class="hd-dot gc-unread" role="img" aria-label="Unread"></i>` : ""}<span class="ell">${esc(lastLine(g))}</span></span></span></button>`;
    }).join("")}<button type="button" class="hd-door gc-new" data-gc="new" data-fk="gc-new">${I.plus}<span>New Group chat</span></button></div>`;
    if (same(out) === html.side) return;
    const fk = el.contains(document.activeElement) ? document.activeElement.dataset.fk : null;
    html.side = same(out);
    el.innerHTML = out;
    if (fk) el.querySelector(`[data-fk="${CSS.escape(fk)}"]`)?.focus({ preventScroll: true });
  }

  // ---- opening a chat ------------------------------------------------------------------
  function resetUi() { S.sel = new Set(); S.full = new Set(); S.sending = false; S.busy = false; S.notice = ""; S.flowBusy = false; S.menu = false; S.mmenu = null; S.proposed = null; Object.keys(html).forEach((k) => { if (k !== "side") html[k] = null; }); }
  function open(id) {
    if (!id) return;
    id = String(id);
    if (id !== S.id) { S.id = id; S.page = null; S.missing = false; resetUi(); }
    document.querySelector(".app").classList.add("mobile-main");
    const hash = `#view=group&id=${encodeURIComponent(id)}`;
    const already = MB.state.view === "group";
    if (location.hash !== hash) location.hash = hash.slice(1);
    if (already) MB.rerenderView();
  }
  addEventListener("hashchange", () => {
    if (MB.state.view !== "group") return;
    const id = idFromHash();
    if (id && id !== S.id) { S.id = id; S.page = null; S.missing = false; resetUi(); MB.rerenderView(); }
  });
  document.addEventListener("click", (e) => {
    if (MB.state.view !== "group" || !e.target.closest("#view [data-mobile-back]")) return;
    e.stopPropagation();
    document.querySelector(".app").classList.remove("mobile-main");
    location.hash = "";
  }, true);

  // ---- the page ------------------------------------------------------------------------
  const paused = (p) => p.status === "paused";
  const money = (n) => `$${(Number(n) || 0).toFixed(2)}`;
  // One plain word after the count: Working… while a Bot answers or a talk runs, Waiting when paused; nothing when idle.
  function stateHtml(p) {
    if (paused(p)) return `<span class="hstat wait" role="status">Waiting</span>`;
    if (S.sending || S.flowBusy || burstOn(p) || ids(p).some((id) => botOf(id)?.working)) return `<span class="hstat work" role="status">Working…</span>`;
    return "";
  }
  function headHtml(p) {
    const lead = botOf(p.leadId), all = ids(p), n = all.length;
    const off = paused(p) || p.status === "archived", dis = off || S.flowBusy, on = burstOn(p);
    const label = `${n} ${n === 1 ? "Bot" : "Bots"}`;
    const work = S.sending || S.flowBusy || burstOn(p) || all.some((id) => botOf(id)?.working);
    const sub = paused(p) ? `${label} · Waiting` : work ? `${label} · Working…` : label;
    return MB.chatKit.header({
      bot: lead, faces: "", facesLabel: all.map((id) => nameOf(id)).join(", "), title: p.name, sub, subClass: paused(p) ? "paused" : work ? "working" : "idle",
      actions: `<div class="gc-turn"><button type="button" class="mb-btn sm gc-turnbtn" data-gc="menu" data-fk="menu" aria-haspopup="menu" aria-expanded="false" aria-label="Turn into" title="Turn into"><span class="gc-tl">Turn into</span><span class="gc-td">${I.down}</span><span class="gc-tm">${I.dots}</span></button></div>`,
    });
  }
  function pinsHtml(p) {
    const pins = p.pins || [];
    if (!pins.length) return "";
    return `<div class="gc-pinbox" role="region" aria-label="Pinned"><div class="gc-pinhead eyebrow">Pinned · ${pins.length} of 5</div><ul class="gc-pinlist">${pins.map((m) => `<li><span class="gc-pinwho">${esc(m.authorName || "You")}</span><span class="gc-pintext ell">${esc(MB.quote ? MB.quote.split(m.text).rest : m.text)}</span><button type="button" class="gc-link" data-gc="pin" data-mid="${m.id}" data-pinned="0" data-fk="up-${m.id}" aria-label="Unpin">Unpin</button></li>`).join("")}</ul></div>`;
  }
  function bannerHtml(p) {
    if (!paused(p)) return "";
    const cap = p.stopReason === "cap";
    const why = cap ? `Paused: the daily cap was reached ($${(Number(p.spentTodayUsd) || 0).toFixed(2)} of $${(Number(p.capUsd) || 0).toFixed(2)}).` : "Paused. Nothing runs until you resume.";
    return `<div class="gc-banner" role="status"><span class="gc-bantext">${esc(why)}</span><button type="button" class="mb-btn sm primary gc-resume" data-gc="resume" data-fk="resume" ${S.busy ? "disabled" : ""}>${S.busy ? "Resuming…" : resumeLabel(p)}</button></div>`;
  }
  // "@Scout" in a message shows as a small chip with the Bot's face. Only members of this chat are matched; the text is already escaped.
  function chips(t) {
    const names = ids(S.page || {}).map((id) => ({ id, n: nameOf(id) })).filter((x) => x.n).sort((a, b) => b.n.length - a.n.length);
    if (!names.length) return t;
    const re = new RegExp(`@(${names.map((x) => x.n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})(?![\\w-])`, "gi");
    return t.replace(re, (all, n) => { const x = names.find((y) => y.n.toLowerCase() === n.toLowerCase()); return x ? `<span class="at">${face(x.id, 16)}${esc(x.n)}</span>` : all; });
  }
  function msgHtml(m) {
    if (m.kind === "system") return `<div class="timestamp gc-system" data-id="${m.id}">${esc(m.text)}</div>`;
    if (m.kind === "pass") return `<div class="timestamp gc-pass" data-id="${m.id}">${esc(m.text)}</div>`;
    if (m.kind === "react") return `<div class="gc-react" data-id="${m.id}"><span>${esc(m.authorName || "")}</span> ${esc(m.text)}</div>`;
    if (m.summary) {
      const who = esc(m.authorName || nameOf(m.authorId));
      const pin = `<button type="button" class="gc-link" data-gc="pin" data-mid="${m.id}" data-pinned="${m.pinned ? 0 : 1}" data-fk="pin-${m.id}">${m.pinned ? "Unpin" : "Pin"}</button>`;
      return `<div class="gc-summary" data-id="${m.id}" role="note" aria-label="Burst summary"><span class="gc-sumcap eyebrow">Summary · ${who}</span><span class="gc-sumtext">${esc(MB.plainSrc(m.fullText || m.text, true)).replace(/\n/g, "<br>")}</span>${m.pinned || m.pinProposed ? pin : ""}</div>`;
    }
    const bot = m.authorId != null;
    const open = S.full.has(m.id), text = open ? m.fullText : m.text;
    const att = MB.attach.render(text, S.page?.leadId);
    const sp = MB.quote && !bot ? MB.quote.split(att.text) : { quotes: [], rest: att.text };
    const body = (sp.quotes.length ? MB.quote.sentHtml(sp.quotes) : "") + att.cards + MB.linkify(chips(esc(bot ? MB.plainSrc(sp.rest, true) : sp.rest))).replace(/\n/g, "<br>");
    const more = m.clipped ? `<button type="button" class="gc-link" data-gc="more" data-mid="${m.id}" data-fk="more-${m.id}" aria-expanded="${open}">${open ? "Show less" : "Read more"}</button>` : "";
    const pinMenu = `<span class="gc-mwrap"><button type="button" class="icon-btn gc-mm" data-gc="msgmenu" data-mid="${m.id}" data-pinned="${m.pinned ? 1 : 0}" data-fk="mm-${m.id}" aria-haspopup="menu" aria-expanded="false" aria-label="Message options" title="Message options">${I.dots}</button></span>`;
    const scope = `groups:${S.id}`, R = MB.reactions;
    const copy = `<button type="button" title="Copy" aria-label="Copy" data-gc-copy="${m.id}"><svg viewBox="0 0 24 24"><rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/></svg></button>`;
    const speak = `<button type="button" title="Read aloud" aria-label="Read aloud" data-act="speak"><svg viewBox="0 0 24 24"><path d="M11 5 6 9H3v6h3l5 4z"/><path class="wave1" d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path class="wave2" d="M18.5 7a7 7 0 0 1 0 10"/><rect class="stopsq" x="14.5" y="8.5" width="7" height="7" rx="1"/></svg></button>`;
    const react = `<button type="button" title="React" aria-label="Add a reaction" data-act="react"><svg viewBox="0 0 24 24"><circle cx="11" cy="12" r="8"/><path d="M8 14c.8 1.2 1.9 1.8 3 1.8s2.2-.6 3-1.8"/><path d="M9 9.5h.01M13 9.5h.01"/><path d="M19 3v4M17 5h4"/></svg></button>`;
    const chipRow = (cls) => (R && m.reactions && m.reactions.length ? R.scoped(m, cls, scope) : "");
    // The same action row as the 1:1 chat: reactions, Copy, React; and here also the message options.
    const acts = `<div class="actions gc-acts">${bot ? chipRow("bot") : ""}${more}${copy}${bot ? speak : ""}${bot && MB.quote ? MB.quote.replyButton() : ""}${react}${pinMenu}</div>`;
    if (!bot) return `<div class="msg-row user gc-msg" data-id="${m.id}" data-scope="${scope}"><div class="gc-col1"><div class="bubble">${body}</div>${chipRow("user")}${acts}</div>${MB.meFace(32)}</div>`;
    const tag = m.tagName ? ` <span class="gc-tag">to ${esc(m.tagName)}</span>` : "";
    return `<div class="msg-row bot gc-msg" data-id="${m.id}" data-scope="groups:${S.id}" data-author="${esc(String(m.authorId))}"><span class="mface">${face(m.authorId, 32)}</span><div class="gc-col1"><div class="bubble"><div class="from">${esc(m.authorName || nameOf(m.authorId))}${tag}</div>${body}</div>${acts}</div></div>`;
  }
  function threadHtml(p) {
    const msgs = p.messages || [];
    if (!msgs.length) return `<div class="hd-empty"><p class="hd-etitle">Say something to the group.</p><p class="hd-etext">Type @ to pick who answers, or @all to ask everyone. If you pick nobody, ${esc(nameOf(p.leadId, p.leadName))} answers. Everyone sees everything.</p></div>`;
    return msgs.map(msgHtml).join("");
  }
  // Who the words in the box name: "@all" (every Bot) and "@Name" (members only). Shown as the same chips as the tapped faces.
  const escRe = (x) => x.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  function typed(p) {
    const t = host?.querySelector("#gc-text")?.value || "";
    const out = { all: false, ids: new Set() };
    if (!t.includes("@")) return out;
    out.all = /(^|[^\w@])@all(?![\w-])/i.test(t);
    for (const id of ids(p)) { const n = nameOf(id); if (n && new RegExp(`(^|[^\\w@])@${escRe(n)}(?![\\w-])`, "i").test(t)) out.ids.add(id); }
    return out;
  }
  const askedIds = (p) => { const t = typed(p); return t.all ? ids(p) : ids(p).filter((id) => S.sel.has(id) || t.ids.has(id)); };
  function facesHtml(p) {
    const t = typed(p);
    const strip = ids(p).map((id) => {
      const on = t.all || S.sel.has(id) || t.ids.has(id);
      return `<button type="button" class="gc-ask ${on ? "on" : ""}" data-gc="ask" data-bid="${esc(id)}" data-fk="ask-${esc(id)}" aria-pressed="${on}" style="--c:${esc(botOf(id)?.color || "#9aa0aa")}" aria-label="Ask ${esc(nameOf(id))}">${face(id, 28)}<span class="ell">${esc(nameOf(id))}</span></button>`;
    }).join("");
    const all = `<button type="button" class="gc-ask gc-all ${t.all ? "on" : ""}" data-gc="all" data-fk="ask-all" aria-pressed="${t.all}" aria-label="Ask everyone"><span class="ell">@all</span></button>`;
    const hint = S.notice || (t.all ? "Asking everyone. Each Bot gives a short answer." : askedIds(p).length ? `Asking ${askedIds(p).map((id) => nameOf(id)).join(", ")}` : "");
    return `<div class="gc-strip" role="group" aria-label="Who are you asking">${all}${strip}</div>${hint ? `<div class="gc-hint ${S.notice ? "warn" : ""}" role="status">${esc(hint)}</div>` : ""}`;
  }
  // The @ list: opens while the word before the cursor starts with "@"; a pick writes "@Name " into the box.
  function atItems(p, q) {
    const all = { key: "all", label: "all", sub: "Everyone, a short answer each" };
    const rest = ids(p).map((id) => ({ key: id, label: nameOf(id), id }));
    return [all, ...rest].filter((x) => x.label.toLowerCase().startsWith(q.toLowerCase()));
  }
  function atHtml(p) {
    if (!S.at || !p) return "";
    const items = atItems(p, S.at.q);
    if (!items.length) return "";
    S.at.i = Math.min(S.at.i, items.length - 1);
    return `<div class="gc-at" role="listbox" aria-label="Pick who to ask">${items.map((x, n) => `<button type="button" role="option" class="gc-at-row ${n === S.at.i ? "on" : ""}" aria-selected="${n === S.at.i}" data-gc="at-pick" data-key="${esc(x.key)}" data-fk="at-${esc(x.key)}">${x.id ? face(x.id, 24) : '<span class="gc-at-all">@</span>'}<span class="ell">${esc(x.label)}</span>${x.sub ? `<small class="ell">${esc(x.sub)}</small>` : ""}</button>`).join("")}</div>`;
  }
  function atScan() {
    const ta = host?.querySelector("#gc-text");
    if (!ta || !S.page) { S.at = null; return; }
    const before = ta.value.slice(0, ta.selectionStart ?? ta.value.length);
    // Closed with Esc: it stays closed until the words before the cursor change.
    if (S.atShut != null && S.atShut === before) { S.at = null; return; }
    S.atShut = null;
    const m = before.match(/(^|\s)@([^\s@]*)$/);
    if (!m) { S.at = null; return; }
    S.at = { from: before.length - m[2].length - 1, q: m[2], i: S.at && S.at.q === m[2] ? S.at.i : 0 };
  }
  function atPick(key) {
    const ta = host?.querySelector("#gc-text");
    if (!ta || !S.at || !S.page) return;
    const word = key === "all" ? "all" : nameOf(key);
    const end = ta.selectionStart ?? ta.value.length;
    ta.value = `${ta.value.slice(0, S.at.from)}@${word} ${ta.value.slice(end)}`;
    const pos = S.at.from + word.length + 2;
    ta.setSelectionRange(pos, pos); ta.focus({ preventScroll: true });
    S.at = null; grow(ta); paintAsk();
  }
  function paintAsk() {
    if (!host || !S.page) return;
    atScan();
    const f = host.querySelector("#gc-faces"), a = host.querySelector("#gc-at");
    const h = facesHtml(S.page);
    if (f && h !== html.faces) { const row = f.querySelector(".gc-strip"), x = row ? row.scrollLeft : 0; html.faces = h; f.innerHTML = h; const r2 = f.querySelector(".gc-strip"); if (r2 && x) r2.scrollLeft = x; }
    const ah = atHtml(S.page);
    if (a && ah !== html.at) { html.at = ah; a.innerHTML = ah; }
  }

  const burstOn = (p) => !!p.burst && (p.burst.state === "open" || p.burst.state === "summary");
  function flowHtml(p) {
    const b = p.burst, on = burstOn(p);
    let line = "";
    if (on) {
      const n = Number(b.messages) || 0, max = Number(b.maxMessages) || 6, c = Number(b.costUsd) || 0, mc = Number(b.maxCostUsd) || 0;
      line = `<div class="gc-burst" role="status"><span class="gc-bline">${b.state === "summary" ? "Writing the summary…" : `${mc > 0 ? `${n} of ${max} messages, $${c.toFixed(2)} of $${mc.toFixed(2)}` : `${n} of ${max} messages, $${c.toFixed(2)}`}`}</span><button type="button" class="mb-btn sm gc-bstop" data-gc="burst-stop" data-fk="burst-stop">Stop</button></div>`;
    }
    let note = "";
    if (S.proposed) {
      const sp = S.proposed, room = MB.rooms?.byName?.(sp.name);
      note = room
        ? `<div class="gc-flownote gc-made" role="status">${stack([sp.botId], 24)}<span class="gc-mt"><b class="ell">${esc(sp.name)}</b><small>Sprint is open.</small></span><button type="button" class="mb-btn sm primary" data-gc="sprint-open" data-sid="${esc(room.id)}" data-fk="sprint-open">Open Sprint</button></div>`
        : `<div class="gc-flownote gc-made" role="status">${stack([sp.botId], 24)}<span class="gc-mt"><b class="ell">${esc(sp.name)}</b><small>Sprint proposed. Needs you: ${esc(nameOf(sp.botId, "the lead"))}'s chat or Today.</small></span><button type="button" class="mb-btn sm" data-gc="card-open" data-fk="card-open">Open request</button></div>`;
    }
    return `${line}${note}`;
  }

  function shell(el) {
    el.innerHTML = `<div class="hd-page gc-page" id="gc-page">
      <header class="hd-head chat-header fade-below" id="gc-head"></header>
      <div class="gc-pinwrap" id="gc-pins"></div>
      <div id="gc-banner"></div>
      
      <div class="hd-scroll" id="gc-scroll"><div class="hd-col gc-colwrap"><div id="gc-thread" class="gc-thread"></div></div></div>
      <div class="composer-wrap gc-compose fade-above">
        <div id="gc-flow"></div>
        <div id="gc-at" class="gc-atwrap"></div>
        <div id="gc-faces"></div>
        ${MB.attach.composer({ kind: "groups", id: S.id, cls: "", form: 'id="gc-form" data-gc-form="send"', textId: "gc-text", textAttrs: 'data-fk="text"', placeholder: "Type @all or @ a Bot's name", max: 2000, micId: "gc-mic", sendId: "gc-send" })}</div></div>`;
    try { MB.mic?.(el.querySelector("#gc-text"), { button: el.querySelector("#gc-mic"), end: true, form: el.querySelector("#gc-form") }); } catch { /* no voice here */ }
  }

  function paint() {
    paintSide();
    if (!host || !host.isConnected || MB.state.view !== "group") { host = null; return; }
    if (MB.quote?.holding(`groups:${S.id}`)) { MB.quote.whenFree(paint, "groups"); return; } // words are selected for a reply: a redraw would clear them
    const $ = (id) => host.querySelector(id);
    const p = S.page;
    MB.quote?.refresh(`groups:${S.id}`);
    if (!p) {
      const t = $("#gc-thread");
      if (t) t.innerHTML = S.missing ? `<div class="hd-empty"><p class="hd-etitle">This Group chat is gone.</p><p class="hd-etext">It may have been archived.</p></div>` : `<div class="hd-empty"><p class="hd-etext">Opening the Group chat…</p></div>`;
      return;
    }
    const set = (key, el, h) => { if (el && h !== html[key]) { html[key] = h; const fk = el.contains(document.activeElement) ? document.activeElement.closest("[data-fk]")?.dataset.fk : null; el.innerHTML = h; if (fk) el.querySelector(`[data-fk="${CSS.escape(fk)}"]`)?.focus({ preventScroll: true }); return true; } return false; };
    set("head", $("#gc-head"), headHtml(p));
    MB.chatKit.tint($("#gc-head"), botOf(p.leadId)?.color);
    set("pins", $("#gc-pins"), pinsHtml(p));
    set("banner", $("#gc-banner"), bannerHtml(p));
    const sc = $("#gc-scroll"), near = !sc || sc.scrollHeight - sc.scrollTop - sc.clientHeight < 80, first = !html.thread;
    if (set("thread", $("#gc-thread"), threadHtml(p)) && sc && (near || first)) sc.scrollTop = sc.scrollHeight;
    paintAsk();
    set("flow", $("#gc-flow"), flowHtml(p));
    const off = paused(p) || p.status === "archived", ta = $("#gc-text");
    if (ta) {
      ta.placeholder = off ? "Paused. Resume to write." : "Type @all or @ a Bot's name";
      ta.disabled = off || S.sending;
      const send = $("#gc-send");
      if (send) send.disabled = off || S.sending;
    }
  }

  // The quote cards say who is asked: the faces tapped in the strip decide over the quoted Bot.
  if (MB.quote) MB.quote.toLine = (scope) => (scope === `groups:${S.id}` && S.sel.size ? [...S.sel].map((id) => nameOf(id)).join(", ") : null);
  // ---- actions -------------------------------------------------------------------------
  const base = () => `/api/groups/${encodeURIComponent(S.id)}`;
  async function send() {
    const ta = host?.querySelector("#gc-text");
    const text = ta?.value.trim();
    const files = MB.attach.ids("groups", S.id);
    if ((!text && !files.length) || S.sending || MB.attach.busy("groups", S.id) || !S.page || paused(S.page)) return;
    S.sending = true; paint();
    // Quoted words: they go first as lines the Bot reads, and the reply goes to the quoted Bot(s) only (or to everyone, if switched on).
    const qt = MB.quote ? MB.quote.peek(`groups:${S.id}`, text.length) : { prefix: "", authors: [], all: false };
    if (qt.ok === false) { MB.toast(MB.quote.tooLong, { kind: "error" }); S.sending = false; paint(); return; }
    const spoken = !!window.__mbVoiceOut && window.__mbVoiceOut === text;
    const body = { text: qt.prefix + text };
    if (spoken) body.voice = true; // words the owner spoke (the talk set them): answered by the quick voice reply
    if (files.length) body.files = files;
    // Typed "@Name" and "@all" are read by the server from the words; only tapped faces are sent as a list.
    if (S.sel.size) body.to = [...S.sel];
    else if (qt.count) { const to = qt.all ? ids(S.page) : qt.authors; if (to.length) body.to = to; }
    try {
      await MB.api("POST", `${base()}/messages`, body);
      ta.value = ""; ta.style.height = "auto";
      MB.quote?.take(`groups:${S.id}`);
      MB.attach.clear("groups", S.id);
      S.sel = new Set(); S.notice = ""; S.at = null; html.faces = null; html.at = null;
    } catch (err) { fail(err); }
    S.sending = false;
    html.thread = null;
    await loadPage();
    reload();
    // Words the owner spoke never put the cursor back in the box: on a phone that opens the keyboard in the middle of a call.
    if (!spoken) host?.querySelector("#gc-text")?.focus({ preventScroll: true });
  }
  async function call(path, body) {
    try { await MB.api("POST", `${base()}${path}`, body); } catch (err) { fail(err); }
    Object.keys(html).forEach((k) => { if (k !== "side") html[k] = null; });
    await loadPage(); reload();
  }
  // Resume after a cap stop raises the daily cap by $1 (at least $2): the button says so.
  const newCap = (p) => (p.stopReason === "cap" && (Number(p.spentTodayUsd) || 0) >= (Number(p.capUsd) || 0) ? Math.max(2, Math.ceil((Number(p.capUsd) || 0) + 1)) : null);
  const resumeLabel = (p) => (newCap(p) ? `Resume (cap $${newCap(p)})` : "Resume");
  async function resume() {
    if (S.busy || !S.page) return;
    S.busy = true; html.banner = null; paint();
    try {
      const cap = newCap(S.page);
      if (cap) await MB.api("PATCH", base(), { cap });
      await MB.api("POST", `${base()}/resume`);
    } catch (err) { fail(err); }
    S.busy = false;
    Object.keys(html).forEach((k) => { if (k !== "side") html[k] = null; });
    await loadPage(); reload();
  }
  async function flow(path, body, done) {
    if (S.flowBusy) return;
    S.flowBusy = true; html.flow = null; paint();
    try { const r = await MB.api("POST", `${base()}${path}`, body); if (done) done(r); }
    catch (err) { fail(err); }
    S.flowBusy = false; html.flow = null; html.thread = null;
    await loadPage(); reload();
  }
  function act(what, t) {
    if (what === "msgmenu") {
      const id = +t.dataset.mid, pinned = t.dataset.pinned === "1";
      MB.menu(t, [{ label: pinned ? "Unpin" : "Pin", onClick: () => call("/pin", { message_id: id, pinned: !pinned }) }], { label: "Message options" });
      return;
    }
    if (what === "menu") {
      const p = S.page; if (!p) return;
      const off = paused(p) || p.status === "archived", dis = off || S.flowBusy, on = burstOn(p);
      const go = (w) => () => act(w, t);
      MB.menu(t, [
        ...(MB.spaces ? [{ label: MB.spaces.t("addTo"), onClick: () => MB.spaces.addDialog("group", p.id, p.name) }, "-"] : []),
        { label: "Let the Bots discuss", value: "A short talk", disabled: dis || on, onClick: go("burst") },
        { label: "Make it a Sprint", value: "A work run", disabled: dis, onClick: go("to-sprint") },
        { label: "Make it a Huddle", value: "One answer", disabled: dis, onClick: go("to-huddle") },
        ...(off ? [] : ["-", { label: "Pause", value: "Stop replies", onClick: go("stop") }]),
        // Archive and Delete live in this one menu (the header has a single menu button on every screen size).
        ...(MB.removal ? ["-", ...(p.status === "archived" ? [] : [{ label: "Archive", icon: "archive", onClick: () => MB.removal.archive("group", p.id, p.name) }]),
          { label: "Delete…", icon: "trash", danger: true, onClick: () => MB.removal.remove("group", p.id, p.name) }] : []),
      ], { label: "Turn into" });
      return;
    }
    switch (what) {
      case "burst": return void flow("/burst", {});
      case "burst-stop": return void flow("/burst/stop");
      case "to-huddle": return void flow("/to-huddle", undefined, (r) => { if (r?.huddleId) { if (MB.huddles?.open) MB.huddles.open(r.huddleId); else location.hash = `view=huddle&id=${encodeURIComponent(r.huddleId)}`; } });
      case "to-sprint": return void flow("/to-sprint", {}, (r) => { S.proposed = { name: r?.name || "", botId: r?.botId || S.page?.leadId }; });
      case "card-open": { const b = S.proposed?.botId; if (b && MB.openBot) MB.openBot(b); else MB.openView("waiting"); return; }
      case "sprint-open": return void MB.rooms?.open?.(t.dataset.sid);
      case "new": return void openDialog(t);
      case "stop": return void call("/stop");
      case "resume": return void resume();
      case "more": { const id = +t.dataset.mid; S.full.has(id) ? S.full.delete(id) : S.full.add(id); html.thread = null; paint(); return; }
      case "pin": return void call("/pin", { message_id: +t.dataset.mid, pinned: t.dataset.pinned === "1" });
      case "ask": {
        const id = t.dataset.bid;
        if (S.sel.has(id)) { S.sel.delete(id); S.notice = ""; }
        else { S.sel.add(id); S.notice = ""; }
        html.faces = null; paint(); return;
      }
      case "all": {
        const ta = host?.querySelector("#gc-text");
        if (!ta) return;
        const has = /(^|[^\w@])@all(?![\w-])/i.test(ta.value);
        ta.value = has ? ta.value.replace(/(^|[^\w@])@all(?![\w-])\s?/gi, "$1") : `@all ${ta.value}`;
        ta.focus({ preventScroll: true }); grow(ta); paintAsk(); return;
      }
      case "at-pick": return void atPick(t.dataset.key);
      default:
    }
  }
  const grow = (el) => { el.style.height = "auto"; el.style.height = `${Math.min(el.scrollHeight, 140)}px`; };
  function wire(el) {
    if (el.dataset.gcWired) return;
    el.dataset.gcWired = "1";
    el.addEventListener("click", (e) => { const t = e.target.closest("[data-gc]"); if (t) act(t.dataset.gc, t); });
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-gc-copy]");
      if (!b) return;
      const m = (S.page?.messages || []).find((x) => x.id === +b.dataset.gcCopy);
      if (!m) return;
      Promise.resolve().then(() => navigator.clipboard.writeText(m.fullText || m.text)).then(() => {
        b.classList.add("copied"); b.title = b.ariaLabel = "Copied";
        setTimeout(() => { b.classList.remove("copied"); b.title = b.ariaLabel = "Copy"; }, 1000);
      }, () => MB.toast("Couldn't copy. Select the text and copy it by hand."));
    });
    el.addEventListener("submit", (e) => { if (e.target.closest("[data-gc-form]")) { e.preventDefault(); send(); } });
    el.addEventListener("input", (e) => { if (e.target.id === "gc-text") { grow(e.target); paintAsk(); } });
    el.addEventListener("keyup", (e) => { if (e.target.id === "gc-text" && /^(Arrow(Left|Right)|Home|End)$/.test(e.key)) paintAsk(); });
    el.addEventListener("keydown", (e) => {
      if (e.target.id === "gc-text" && S.at && S.page && !e.isComposing) {
        const items = atItems(S.page, S.at.q);
        if (items.length) {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); S.at.i = (S.at.i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length; html.at = null; const a = host.querySelector("#gc-at"); html.at = a.innerHTML = atHtml(S.page); return; }
          if (e.key === "Enter" || e.key === "Tab") { e.preventDefault(); atPick(items[Math.min(S.at.i, items.length - 1)].key); return; }
        }
        if (e.key === "Escape") { e.preventDefault(); S.atShut = e.target.value.slice(0, e.target.selectionStart ?? e.target.value.length); S.at = null; paintAsk(); return; }
      }
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing && e.target.id === "gc-text" && !matchMedia("(pointer: coarse)").matches) { e.preventDefault(); send(); }
    });
  }

  MB.view({
    id: "group", title: "Group chat", order: 42, nav: false, header: false, layout: "full", hideInBox: true,
    render(el) {
      host = el;
      Object.keys(html).forEach((k) => { if (k !== "side") html[k] = null; });
      const hashId = idFromHash();
      if (hashId && hashId !== S.id) { S.id = hashId; S.page = null; S.missing = false; resetUi(); }
      shell(el); wire(el); paint(); loadPage();
    },
  });

  // ---- the Bots screen part and the New Group chat window ---------------------------------
  MB.sidebarPart(paintSide);
  document.getElementById("gc-side").addEventListener("click", (e) => {
    const row = e.target.closest("[data-gid]");
    if (row && S.vc && S.vc[row.dataset.gid]) return void (location.hash = `view=code&id=${encodeURIComponent(S.vc[row.dataset.gid])}`);
    if (row) return void open(row.dataset.gid);
    if (e.target.closest('[data-gc="new"]')) openDialog(e.target.closest("button"));
  });
  MB.command({ id: "new-group", title: "New Group chat", note: "You and 2 to 6 Bots, all see all", run: () => openDialog(null) });

  const trapKeys = (e) => {
    if (!dlg) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeDialog(); return; }
    if (e.key !== "Tab") return;
    const f = [...dlg.el.querySelectorAll("button, input, select, textarea")].filter((x) => !x.disabled && x.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (!dlg.el.contains(document.activeElement)) { e.preventDefault(); first.focus(); }
    else if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };
  function openDialog(ret) {
    if (dlg) return;
    const bots = MB.bots().filter((b) => !b.hidden);
    const el = document.createElement("div");
    el.className = "modal-backdrop";
    el.innerHTML = `<form class="modal hd-modal gc-modal" role="dialog" aria-modal="true" aria-labelledby="gc-dlg-title" autocomplete="off" novalidate>
      <div class="modal-head"><h3 id="gc-dlg-title">New Group chat</h3><button type="button" class="modal-close icon-btn" data-d="close" title="Close" aria-label="Close">${I.x}</button></div>
      <div class="modal-body">
        <label class="mb-field">Name<input id="gc-name" autocomplete="group-name" maxlength="60" placeholder="e.g. Launch team" /></label>
        <div class="mb-field"><span class="hd-flabel">Pick 2 to 6 Bots <span class="hint" id="gc-count"></span></span>
          <div class="hd-tiles" id="gc-tiles">${bots.map((b) => `<button type="button" class="hd-tile gc-tile" data-bid="${esc(b.id)}" aria-pressed="false" style="--c:${esc(b.color || "#9aa0aa")}">${MB.avatarP(b, 40, { identity: true })}<span class="hd-tn ell">${esc(b.name)}</span></button>`).join("")}</div></div>
        <div class="mb-field"><span class="hd-flabel">Lead <span class="hint">answers when nobody is named</span></span><div class="gc-leads" id="gc-leads"></div></div>
        <div class="nb-error" id="gc-error" role="alert" hidden></div>
      </div>
      <div class="modal-foot"><button type="button" class="mb-btn" data-d="close">Cancel</button><button type="submit" class="mb-btn primary" id="gc-create">Create</button></div></form>`;
    document.body.appendChild(el);
    if (MB.pickSearch) MB.pickSearch(el.querySelector("#gc-tiles"), ".gc-tile");
    dlg = { el, ret: ret || document.activeElement, sel: [], lead: null, busy: false };
    const form = el.querySelector("form"), say = (t) => { const x = form.querySelector("#gc-error"); x.textContent = t; x.hidden = !t; };
    const sync = () => {
      if (!dlg.sel.includes(dlg.lead)) dlg.lead = dlg.sel[0] || null;
      form.querySelectorAll(".gc-tile").forEach((b) => { const on = dlg.sel.includes(b.dataset.bid); b.setAttribute("aria-pressed", String(on)); b.classList.toggle("on", on); });
      form.querySelector("#gc-count").textContent = `${dlg.sel.length} of 6`;
      form.querySelector("#gc-leads").innerHTML = dlg.sel.length ? dlg.sel.map((id) => `<button type="button" class="gc-ask ${id === dlg.lead ? "on" : ""}" data-lead="${esc(id)}" aria-pressed="${id === dlg.lead}">${face(id, 28)}<span class="ell">${esc(nameOf(id))}</span></button>`).join("") : `<span class="hint">Pick the Bots first.</span>`;
    };
    sync();
    el.addEventListener("mousedown", (e) => { if (e.target === el) closeDialog(); });
    form.addEventListener("click", (e) => {
      if (e.target.closest("[data-d=close]")) return closeDialog();
      const l = e.target.closest("[data-lead]");
      if (l) { dlg.lead = l.dataset.lead; return sync(); }
      const t = e.target.closest(".gc-tile");
      if (!t) return;
      const id = t.dataset.bid, i = dlg.sel.indexOf(id);
      if (i >= 0) dlg.sel.splice(i, 1);
      else if (dlg.sel.length >= 6) return say("A Group chat has 6 Bots at most.");
      else dlg.sel.push(id);
      say(""); sync();
    });
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (dlg.busy) return;
      const name = form.querySelector("#gc-name").value.trim();
      if (!name) { say("Give the Group chat a name."); return void form.querySelector("#gc-name").focus(); }
      if (dlg.sel.length < 2) return say("Pick at least 2 Bots.");
      dlg.busy = true; form.querySelector("#gc-create").disabled = true; say("");
      try {
        const g = await MB.api("POST", "/api/groups", { name, lead: dlg.lead, members: [...dlg.sel] });
        closeDialog(false);
        await loadList();
        open(g.id);
      } catch (err) {
        say(MB.plain(err.message) || "That didn't work. Try again.");
        if (dlg) { dlg.busy = false; form.querySelector("#gc-create").disabled = false; }
      }
    });
    document.addEventListener("keydown", trapKeys, true);
    form.querySelector("#gc-name").focus();
  }
  function closeDialog(refocus = true) {
    if (!dlg) return;
    const { el, ret } = dlg;
    dlg = null;
    document.removeEventListener("keydown", trapKeys, true);
    el.remove();
    if (refocus && ret && ret.isConnected) try { ret.focus(); } catch { /* gone */ }
  }

  // ---- live updates ---------------------------------------------------------------------
  MB.on("group", (e) => {
    reload();
    // Deleted: do not ask the server for the page again; show it as gone.
    if (e && e.deleted && e.groupId === S.id) { S.page = null; S.missing = true; html.thread = null; paint(); return; }
    if (S.id && MB.state.view === "group" && (!e || !e.groupId || e.groupId === S.id)) soon("page", loadPage, 150);
  });
  MB.on("resync", () => { reload(); if (S.id && MB.state.view === "group") soon("page", loadPage, 150); });
  MB.on("bot", () => soon("paint", () => { html.head = null; html.faces = null; paint(); }, 150)); // the side list compares itself (same()), so it is not forced
  MB.on("room", () => { if (S.proposed && MB.state.view === "group") soon("flow", () => { html.flow = null; paint(); }, 400); });
  // Read aloud (features/speech.js asks here): a Bot's whole message, not the clipped one on screen, and not the name above it.
  (MB.speechSources ||= []).push((row) => {
    if (!row.classList.contains("gc-msg")) return undefined;
    const m = (S.page?.messages || []).find((x) => String(x.id) === row.dataset.id);
    if (!m) return undefined;
    return (m.authorId != null ? MB.plainSrc(MB.attach.render(m.fullText || m.text, S.page?.leadId).text, true) : MB.attach.render(m.fullText || m.text, S.page?.leadId).text).replace(/\s+/g, " ").trim();
  });
  MB.groups = { list: () => live(), open: (id) => open(id), start: () => openDialog(document.activeElement), off: () => S.off };

  loadList();
})();
