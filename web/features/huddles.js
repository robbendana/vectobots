// MegaBots feature: Huddles. A Huddle is a standing group chat: you ask one question, the lead picks the Bots it concerns, each answers once,
// and you get one answer card (the lead's answer, each Bot's position) with three buttons. This file draws the Huddles list under the
// Sprints, the New Huddle window and the Huddle page. All state lives on the server (/api/huddles). The page reloads on the live event
// { type: "huddle", huddleId }. Code and routes say "huddles"; the owner reads Huddle and Sprint.
(() => {
  "use strict";
  const { esc } = MB;

  const S = {
    list: [], off: false, // every Huddle the server lists; no module on this server
    id: null, page: null, missing: false, // the Huddle the page shows: GET /huddles/{id}
    decisions: false, // the decisions list is open
    open: new Set(), // older asks the owner expanded
    sel: new Set(), // "ask only these": the faces tapped in the box
    pick: false, // the chooser under the box is open
    busy: new Set(), // "askId:action" being sent
    sending: false,
  };
  let host = null, dlg = null;
  const html = { head: "", strip: "", thread: "", pick: "", side: "" };
  const timers = {};
  const soon = (key, fn, ms = 200) => { clearTimeout(timers[key]); timers[key] = setTimeout(fn, ms); };
  const fail = (err) => MB.toast(MB.plain(err?.message) || "That didn't work. Try again.", { kind: "error" });

  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I = {
    plus: ic('<path d="M12 5v14M5 12h14"/>'),
    dots: ic('<circle cx="5.5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18.5" cy="12" r="1.2"/>'),
    check: ic('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
    back: ic('<path d="M15 6l-6 6 6 6"/>'),
    right: ic('<path d="M9 5l7 7-7 7"/>'),
    chev: ic('<path d="M6 9l6 6 6-6"/>'),
    up: ic('<path d="M12 19V6M6 12l6-6 6 6"/>'),
    mic: ic('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>'),
    speak: ic('<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>'),
    x: ic('<path d="M6 6l12 12M18 6L6 18"/>'),
    spark: ic('<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/>'),
  };

  // ---- small helpers -----------------------------------------------------------------
  const ms = (t) => (!t ? 0 : t < 1e12 ? t * 1000 : t);
  const money = (x) => (Number(x) > 0 && Number(x) < 0.01 ? "under $0.01" : `$${(Number(x) || 0).toFixed(2)}`);
  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const botOf = (id) => MB.bot(id) || null;
  const nameOf = (id, fallback) => botOf(id)?.name || fallback || "A Bot";
  const face = (id, size, o = {}) => { const b = botOf(id); return b ? MB.avatarP(b, size, o) : `<span class="hd-noface" style="width:${size}px;height:${size}px"></span>`; };
  const still = (id, size) => face(id, size, { identity: true });
  const live = () => S.list.filter((h) => h.status !== "archived");
  const idFromHash = () => { const m = location.hash.match(/^#view=huddle&id=([\w-]+)/); return m ? decodeURIComponent(m[1]) : null; };
  const secs = (a) => { const d = Math.max(0, Math.round((ms(a.readyAt) - ms(a.startedAt)) / 1000)); return d < 90 ? `${d} sec` : `${Math.round(d / 60)} min`; };
  const dayOf = (t) => { const x = ms(t); if (!x) return ""; try { return MB.zone.daysAgo(x) < 6 ? MB.zone.fmt({ weekday: "short" }, x) : MB.zone.fmt({ month: "short", day: "numeric" }, x); } catch { return ""; } };
  const POS = {
    agrees: ["Agrees", "ok"], agrees_if: ["Agrees if", "okif"], "agrees-if": ["Agrees if", "okif"],
    disagrees: ["Disagrees", "no"], none: ["No answer", "none"],
  };
  const working = (a) => ["picking", "answering", "concluding", "settling"].includes(a.state);
  const mine = (h) => (h?.members || []);
  // Up to 4 small still faces, then "+n".
  function stack(ids, size = 24, max = 4) {
    const shown = ids.slice(0, max), extra = Math.max(0, ids.length - max);
    return `<span class="hd-stack" style="--s:${size}px">${shown.map((id) => still(id, size)).join("")}${extra ? `<i class="hd-extra">+${extra}</i>` : ""}</span>`;
  }

  // ---- data ---------------------------------------------------------------------------
  async function loadList() {
    try {
      const list = await MB.api("GET", "/api/huddles");
      S.list = Array.isArray(list) ? list : [];
      S.off = false;
    } catch (err) {
      S.list = [];
      S.off = err.status === 404; // no Huddles on this server: the column stays without the section
    }
    paintSide();
    try { MB.waiting?.repaint?.(); } catch { /* Today paints itself later */ }
  }
  let pageSeq = 0; // an older response never overwrites a newer one
  async function loadPage() {
    const id = S.id;
    if (!id) return;
    const seq = ++pageSeq;
    try {
      const page = await MB.api("GET", `/api/huddles/${encodeURIComponent(id)}`);
      if (id !== S.id || seq !== pageSeq) return;
      S.page = page; S.missing = false;
    } catch (err) {
      if (id !== S.id || seq !== pageSeq) return;
      if (err.status === 404) S.missing = true; else console.error(err);
    }
    paint();
  }
  const reload = () => soon("list", loadList, 150);

  // ---- the left column: Huddles under the Sprints --------------------------------------
  function sideLine(h) {
    if (h.open > 0) return { st: "needs", text: "Answer ready" };
    if (h.working) return { st: "working", text: "Asking…" };
    if (h.decisions > 0) return { st: "idle", text: plural(h.decisions, "decision", "decisions") };
    return { st: "idle", text: `${h.leadName || nameOf(h.leadId, "The lead")} leads` };
  }
  // Each face picture gets new ids on every draw, so lists are compared with those ids made equal: a Bot event that changes nothing here leaves the list alone.
  const same = (h) => h.replace(/\bfb\d+\b/g, "fb");
  function paintSide() {
    const el = document.getElementById("hd-side");
    if (!el) return;
    el.hidden = S.off;
    if (S.off) return;
    const rows = live().sort((a, b) => (MB.pins ? MB.pins.rank("huddle", a.id) - MB.pins.rank("huddle", b.id) : 0) || (b.open > 0) - (a.open > 0) || (ms(b.updatedAt) - ms(a.updatedAt)));
    const label = rows.length ? '<div class="rm-label"><span class="eyebrow">Huddles</span></div>' : `<div class="rm-label"><span class="eyebrow">Huddles</span><button type="button" class="icon-btn sm" data-hd="new" data-fk="hd-new" title="New Huddle" aria-label="New Huddle">${I.plus}</button></div>`;
    const out = `${label}<div class="rm-wall">${rows.map((h, i) => {
      const L = sideLine(h), lead = botOf(h.leadId), on = MB.state.view === "huddle" && S.id === h.id;
      const ids = [h.leadId, ...mine(h).filter((m) => m !== h.leadId)].filter(Boolean);
      return `<button type="button" class="bot-row cell wide room-row hd-row s-${L.st} ${on ? "on active" : ""}" data-hid="${esc(h.id)}" data-t="${ms(h.updatedAt)}" data-fk="hid-${esc(h.id)}" style="--c:${esc(lead?.color || "#9aa0aa")};--i:${i}" title="${esc(h.name)}">${stack(ids, 28, 1)}
        <span class="meta"><span class="name"><span class="ell">${MB.u(h.name)}</span></span><span class="preview ${L.st === "needs" ? "needs" : ""}">${L.st === "needs" ? '<i class="hd-dot"></i>' : ""}${esc(L.text)}</span></span></button>`;
    }).join("")}${rows.length ? `<button type="button" class="hd-door" data-hd="new" data-fk="hd-new">${I.plus}<span>New Huddle</span></button>` : ""}</div>`;
    el.classList.toggle("hd-none", !rows.length);
    if (same(out) === html.side) return;
    const fk = el.contains(document.activeElement) ? document.activeElement.dataset.fk : null;
    html.side = same(out);
    el.innerHTML = out;
    if (fk) el.querySelector(`[data-fk="${CSS.escape(fk)}"]`)?.focus({ preventScroll: true });
  }

  // ---- opening a Huddle ----------------------------------------------------------------
  function resetUi() { S.decisions = false; S.open = new Set(); S.sel = new Set(); S.busy = new Set(); S.sending = false; Object.keys(html).forEach((k) => { if (k !== "side") html[k] = ""; }); }
  function open(id) {
    if (!id) return;
    id = String(id);
    if (id !== S.id) { S.id = id; S.page = null; S.missing = false; resetUi(); }
    document.querySelector(".app").classList.add("mobile-main");
    const hash = `#view=huddle&id=${encodeURIComponent(id)}`;
    const already = MB.state.view === "huddle";
    if (location.hash !== hash) location.hash = hash.slice(1);
    if (already) MB.rerenderView();
  }
  addEventListener("hashchange", () => {
    if (MB.state.view !== "huddle") return;
    const id = idFromHash();
    if (id && id !== S.id) { S.id = id; S.page = null; S.missing = false; resetUi(); MB.rerenderView(); }
  });
  // Phone: the back arrow goes to the Bots.
  document.addEventListener("click", (e) => {
    if (MB.state.view !== "huddle" || !e.target.closest("#view [data-mobile-back]")) return;
    e.stopPropagation();
    document.querySelector(".app").classList.remove("mobile-main");
    location.hash = "";
  }, true);

  // ---- the page ------------------------------------------------------------------------
  // One plain word under the name: Working… while the Bots answer, Needs you when an answer waits for your choice; nothing when idle.
  function stateHtml(p) {
    const a = (p.asks || []).slice(-1)[0];
    if (!a) return "";
    if (working(a)) return `<span class="hstat work" role="status">Working…</span>`;
    if (a.state === "ready") return `<span class="hstat needs" role="status">Needs you</span>`;
    return "";
  }
  function headHtml(p) {
    const lead = botOf(p.leadId), ids = [p.leadId, ...mine(p).filter((m) => m !== p.leadId)].filter(Boolean);
    const st = stateHtml(p).replace(/<[^>]+>/g, "").trim();
    const label = `${ids.length} ${ids.length === 1 ? "Bot" : "Bots"}`;
    return MB.chatKit.header({
      bot: lead, faces: "", facesLabel: ids.map((id) => nameOf(id)).join(", "), title: p.name, sub: st ? `${label} · ${st}` : label, subClass: /need/i.test(st) ? "needs" : st ? "working" : "idle",
      actions: `<button type="button" class="icon-btn hd-more" data-hd="menu" data-fk="menu" title="More" aria-label="More" aria-haspopup="menu" aria-expanded="false">${I.dots}</button>`,
    });
  }
  function stripHtml(p) {
    const ds = (p.decisions || []).slice().sort((a, b) => ms(b.at) - ms(a.at));
    if (!ds.length) return "";
    const rows = S.decisions ? `<ul class="hd-dlist">${ds.map((d) => `<li><span class="hd-tick">${I.check}</span><span class="hd-dtext" translate="no">${MB.linkify(esc(MB.plainSrc(d.text, true)))}</span><span class="hd-day mono">${esc(dayOf(d.at))}</span></li>`).join("")}</ul>` : "";
    return `<div class="hd-decisions ${S.decisions ? "open" : ""}"><button type="button" class="hd-strip" data-hd="decisions" data-fk="decisions" aria-expanded="${S.decisions}" aria-label="${esc(plural(ds.length, "decision", "decisions"))}. ${S.decisions ? "Hide the list" : "Show the list"}"><span class="hd-tick">${I.check}</span><span class="hd-dtext ell" translate="no">${esc(ds[0].text)}</span><span class="hd-count mono">${esc(plural(ds.length, "decision", "decisions"))}</span><span class="hd-chev">${I.chev}</span></button>${rows}</div>`;
  }

  // What each asked Bot is doing now, in the Bots' own words ("Scout is answering"). At most two faces move.
  function workHtml(p, a) {
    const lead = p.leadId, byBot = new Map((a.answers || []).map((x) => [x.botId, x]));
    const rows = [];
    let moving = 0;
    const row = (id, text, done, go) => {
      const anim = go && moving < 2 ? (moving++, true) : false;
      rows.push(`<div class="hd-wrow ${done ? "done" : ""}"><span class="hd-wface">${anim ? face(id, 40, { state: "working", still: false }) : face(id, 40, { identity: true })}${done ? `<i class="hd-wtick">${I.check}</i>` : ""}</span><span class="hd-wtext"><b>${esc(nameOf(id))}</b> ${esc(text)}</span></div>`);
    };
    if (a.state === "picking") row(lead, "is choosing who to ask", false, true);
    else {
      const second = a.state === "settling" || a.round === 1;
      const asked = (a.askedIds || []).filter((id) => id !== lead || byBot.has(id));
      const who = a.state === "settling" ? asked.filter((id) => byBot.get(id)?.position === "disagrees" || byBot.get(id)?.round === 1) : asked;
      for (const id of who) {
        const x = byBot.get(id), done = a.state === "settling" ? x?.round === 1 : !!x;
        row(id, done ? MB.t(second ? "answered again" : "answered") : (second ? "is answering again" : "is answering"), done, !done);
      }
      if (a.state === "concluding") row(lead, "is writing the answer", false, true);
      else if (a.state === "settling") row(lead, "is waiting for the Bots", false, false);
    }
    return `<div class="hd-work" role="status" aria-live="polite">${rows.join("")}</div>`;
  }

  function cardHtml(p, a, o = {}) {
    const lead = botOf(p.leadId), n = (a.askedIds || []).length;
    const rows = (a.answers || []).map((x) => {
      const [word, k] = POS[x.position] || POS.none;
      const b = botOf(x.botId);
      return `<div class="hd-ans k-${k}" style="--c:${esc(b?.color || "#9aa0aa")}">${still(x.botId, 32)}<div class="hd-ansbody"><div class="hd-pos"><b>${esc(x.name || nameOf(x.botId))}</b> · ${esc(word)}</div><div class="hd-line" data-quotable data-scope="huddles:${S.id}" data-who="${esc(x.name || nameOf(x.botId))}">${x.position === "none" ? "" : MB.linkify(esc(MB.plainSrc(x.line, true)))}</div></div>${x.position === "none" || !x.line ? "" : `<button type="button" class="hd-say" data-hd="listenbot" data-speak-id="huddle-${a.id}-${esc(String(x.botId))}" data-aid="${a.id}" data-bid="${esc(String(x.botId))}" data-fk="listenbot-${a.id}-${esc(String(x.botId))}" aria-label="Listen" title="Listen"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M11 5 6 9H3v6h3l5 4z"/><path class="wave1" d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path class="wave2" d="M18.5 7a7 7 0 0 1 0 10"/><rect class="stopsq" x="14.5" y="8.5" width="7" height="7" rx="1"/></svg></button>`}</div>`;
    }).join("");
    const key = `${a.id}:`;
    const busy = (k) => S.busy.has(key + k);
    const btns = o.actions && a.incomplete ? `<div class="hd-actions"><p class="hd-again">Ask again.</p></div>` : o.actions ? `<div class="hd-actions">
        <button type="button" class="hd-go" data-hd="go" data-aid="${a.id}" data-fk="go-${a.id}" ${S.busy.size ? "disabled" : ""}>${busy("go") ? "Saving…" : "Use this answer"}</button>
        <div class="hd-two">${a.canSettle ? `<button type="button" class="hd-alt" data-hd="settle" data-aid="${a.id}" data-fk="settle-${a.id}" ${S.busy.size ? "disabled" : ""}>${busy("settle") ? "Asking…" : "Ask them to agree"}</button>` : ""}
        <button type="button" class="hd-alt" data-hd="sprint" data-aid="${a.id}" data-fk="sprint-${a.id}" ${S.busy.size ? "disabled" : ""}>${busy("sprint") ? "Starting…" : "Make it a Sprint"}</button></div></div>` : "";
    return `<article class="hd-card ${o.actions ? "now" : ""}" style="--c:${esc(lead?.color || "#5b9dff")}" aria-label="The answer">
      <div class="hd-chead">${still(p.leadId, 32)}<div class="hd-ctitle"><div class="hd-who"><b>${esc(nameOf(p.leadId, p.leadName))}</b> <span>· the answer</span></div><div class="hd-meta mono">asked ${esc(plural(n, "Bot", "Bots"))}</div></div></div>
      <p class="hd-answer" data-quotable data-scope="huddles:${S.id}" data-who="${esc(nameOf(p.leadId, p.leadName))}">${esc(MB.plainSrc(a.leadAnswer || "", true))}</p>
      <button type="button" class="hd-listen" data-hd="listen" data-speak-id="huddle-${a.id}" data-aid="${a.id}" data-fk="listen-${a.id}" aria-label="Listen">${I.speak}<span class="hd-listen-t">Listen</span></button>
      ${btns}${rows ? `<details class="more hd-said"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>See what each Bot said (${(a.answers || []).length})</span></summary><div class="more-b"><div class="hd-answers">${rows}</div></div></details>` : ""}</article>`;
  }

  function decidedHtml(a) {
    return `<div class="hd-decided"><span class="hd-tick big">${I.check}</span><div><span class="hd-dlabel">Decided</span><p translate="no">${esc(MB.plainSrc(a.leadAnswer || "", true))}</p></div><button type="button" class="hd-say" data-hd="listen" data-speak-id="huddle-${a.id}" data-aid="${a.id}" data-fk="listen-d-${a.id}" aria-label="Listen" title="Listen"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M11 5 6 9H3v6h3l5 4z"/><path class="wave1" d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path class="wave2" d="M18.5 7a7 7 0 0 1 0 10"/><rect class="stopsq" x="14.5" y="8.5" width="7" height="7" rx="1"/></svg></button></div>`;
  }
  function sprintHtml(a) {
    return `<div class="hd-decided sprint"><span class="hd-tick big">${I.spark}</span><div><span class="hd-dlabel">Sprint started</span><p translate="no">${esc(MB.plainSrc(a.leadAnswer || "", true))}</p>${a.sprintId ? `<button type="button" class="hd-link" data-hd="sprint-open" data-sid="${esc(a.sprintId)}" data-fk="so-${a.id}">Open the Sprint ${I.right}</button>` : ""}</div></div>`;
  }
  const question = (a) => { const att = MB.attach.render(a.text, S.page?.leadId); const sp = MB.quote ? MB.quote.split(att.text) : { quotes: [], rest: att.text }; att.text = sp.rest; return `<div class="hd-q"><div class="msg-row user"><div class="bubble">${sp.quotes.length ? MB.quote.sentHtml(sp.quotes) : ""}${att.cards}${esc(att.text).replace(/\n/g, "<br>")}</div>${MB.meFace(32)}</div></div>`; };

  function outcome(p, a, isNow) {
    if (working(a)) return workHtml(p, a);
    if (a.state === "ready") return cardHtml(p, a, { actions: isNow });
    if (a.state === "decided") return decidedHtml(a);
    if (a.state === "sprint") return sprintHtml(a);
    return "";
  }
  function oldHtml(p, a) {
    const open = S.open.has(a.id);
    const tag = a.state === "decided" ? "Decided" : a.state === "sprint" ? "Sprint" : "Closed";
    return `<section class="hd-old ${open ? "open" : ""}"><button type="button" class="hd-oldbtn" data-hd="old" data-aid="${a.id}" data-fk="old-${a.id}" aria-expanded="${open}"><span class="hd-tick ${a.state === "decided" || a.state === "sprint" ? "" : "dim"}">${a.state === "sprint" ? I.spark : I.check}</span><span class="hd-oldt ell">${esc(MB.quote ? MB.quote.split(MB.attach.plain(a.text)).rest : MB.attach.plain(a.text))}</span><span class="hd-oldr mono">${esc(tag)}</span><span class="hd-chev">${I.chev}</span></button>
      ${open ? `<div class="hd-oldbody">${question(a)}${a.state === "ready" ? cardHtml(p, a, {}) : outcome(p, a, false)}</div>` : ""}</section>`;
  }
  function threadHtml(p) {
    const asks = p.asks || [];
    if (!asks.length) {
      const ids = [p.leadId, ...mine(p).filter((m) => m !== p.leadId)].filter(Boolean);
      return `<div class="hd-empty"><p class="hd-etitle">Ask the huddle one question.</p><p class="hd-etext">${esc(nameOf(p.leadId, p.leadName))} picks the Bots it concerns. Each answers once, and you get one answer to act on.</p></div>`;
    }
    const last = asks[asks.length - 1];
    const older = asks.slice(0, -1).map((a) => oldHtml(p, a)).join("");
    return `${older ? `<div class="hd-olds">${older}</div>` : ""}${question(last)}${outcome(p, last, true)}`;
  }

  // The box: the chooser row ("ask only these") above it. The text box itself is built once, so what you type stays.
  function pickHtml(p) {
    const ids = [p.leadId, ...mine(p).filter((m) => m !== p.leadId)].filter(Boolean);
    return `<div class="hd-pickrow"><div class="hd-picks" role="group" aria-label="Ask only these Bots">${ids.map((id) => `<button type="button" class="hd-pk ${S.sel.has(id) ? "on" : ""}" data-hd="pick" data-bid="${esc(id)}" data-fk="pk-${esc(id)}" aria-pressed="${S.sel.has(id)}" style="--c:${esc(botOf(id)?.color || "#9aa0aa")}">${still(id, 24)}<span class="ell">${esc(nameOf(id))}</span></button>`).join("")}</div></div>`;
  }
  function busyAsk(p) { const a = (p?.asks || []).slice(-1)[0]; return !!a && working(a); }

  function shell(el) {
    el.innerHTML = `<div class="hd-page" id="hd-page">
      <header class="hd-head chat-header fade-below" id="hd-head"></header>
      <div class="hd-stripwrap" id="hd-strip"></div>
      <div class="hd-scroll" id="hd-scroll"><div class="hd-col"><div id="hd-thread" class="hd-thread"></div></div></div>
      <div class="composer-wrap fade-above"><div id="hd-pick"></div>
        ${MB.attach.composer({ kind: "huddles", id: S.id, form: 'id="hd-form" data-hd-form="ask"', textId: "hd-text", textAttrs: 'data-fk="text"', placeholder: "Ask the huddle", max: 2000, micId: "hd-mic", sendId: "", send: 'data-fk="send"' })}</div></div>`;
    // The same box and voice typing as every other chat.
    try { MB.mic?.(el.querySelector("#hd-text"), { button: el.querySelector("#hd-mic"), end: true, form: el.querySelector("#hd-form") }); } catch { /* no voice here */ }
  }

  function paint() {
    paintSide();
    if (!host || !host.isConnected || MB.state.view !== "huddle") { host = null; return; }
    if (MB.quote?.holding(`huddles:${S.id}`)) { MB.quote.whenFree(paint, "huddles"); return; } // words are selected for a reply: a redraw would clear them
    const $ = (id) => host.querySelector(id);
    const p = S.page;
    MB.quote?.refresh(`huddles:${S.id}`);
    if (!p) {
      const t = $("#hd-thread");
      if (t) t.innerHTML = S.missing ? `<div class="hd-empty"><p class="hd-etitle">This Huddle is gone.</p><p class="hd-etext">It may have been archived.</p></div>` : `<div class="hd-empty"><p class="hd-etext">Opening the Huddle…</p></div>`;
      return;
    }
    const set = (key, el, h) => { if (el && h !== html[key]) { html[key] = h; const fk = el.contains(document.activeElement) ? document.activeElement.closest("[data-fk]")?.dataset.fk : null; el.innerHTML = h; if (fk) el.querySelector(`[data-fk="${CSS.escape(fk)}"]`)?.focus({ preventScroll: true }); return true; } return false; };
    set("head", $("#hd-head"), headHtml(p));
    MB.chatKit.tint($("#hd-head"), botOf(p.leadId)?.color);
    set("strip", $("#hd-strip"), stripHtml(p));
    const sc = $("#hd-scroll"), near = !sc || sc.scrollHeight - sc.scrollTop - sc.clientHeight < 80, first = !html.thread;
    if (set("thread", $("#hd-thread"), threadHtml(p)) && sc && (near || first)) sc.scrollTop = sc.scrollHeight;
    { const row = $("#hd-pick .hd-picks"), x = row ? row.scrollLeft : 0; set("pick", $("#hd-pick"), pickHtml(p)); const r2 = $("#hd-pick .hd-picks"); if (r2 && x) r2.scrollLeft = x; }
    const wait = busyAsk(p), ta = $("#hd-text");
    if (ta) {
      ta.placeholder = wait ? "Answer coming…" : S.sel.size ? "Ask the huddle" : `Ask the huddle (${nameOf(p.leadId, p.leadName)} picks who answers)`;
      ta.disabled = wait || S.sending;
      const send = $("#hd-form .send");
      if (send) send.disabled = wait || S.sending;
    }
    MB.speech?.paint?.();
  }

  // ---- actions -------------------------------------------------------------------------
  const base = () => `/api/huddles/${encodeURIComponent(S.id)}`;
  async function decide(kind, aid) {
    const key = `${aid}:${kind}`;
    if (S.busy.size) return;
    S.busy.add(key); html.thread = ""; paint();
    try {
      const r = await MB.api("POST", `${base()}/asks/${aid}/${kind}`, kind === "sprint" ? {} : undefined);
      if (kind === "sprint" && r?.sprintId) MB.toast("Sprint started.", { ms: 1400 }) /* short: it must not sit over the decision card */;
    } catch (err) { fail(err); }
    S.busy.delete(key);
    html.thread = "";
    await loadPage();
    reload();
  }
  async function send() {
    const ta = host?.querySelector("#hd-text");
    const text = ta?.value.trim();
    const files = MB.attach.ids("huddles", S.id);
    if ((!text && !files.length) || S.sending || MB.attach.busy("huddles", S.id) || !S.page || busyAsk(S.page)) return;
    const spoken = !!window.__mbVoiceOut && window.__mbVoiceOut === text; // words the owner spoke: the cursor stays out of the box (no phone keyboard in a call)
    S.sending = true; paint();
    const qt = MB.quote ? MB.quote.peek(`huddles:${S.id}`, text.length) : { prefix: "", ok: true };
    if (qt.ok === false) { MB.toast(MB.quote.tooLong, { kind: "error" }); S.sending = false; paint(); return; }
    const body = { text: qt.prefix + text, voice: spoken };
    if (files.length) body.files = files;
    if (S.sel.size) body.bots = [...S.sel];
    else {
      const others = (S.page.members || []).filter((id) => id !== S.page.leadId);
      if (/\B@all\b/i.test(text)) body.bots = others;
      else {
        let scan = text;
        const tagged = others
          .map((id) => ({ id, name: MB.bot(id)?.name || "" }))
          .filter((m) => m.name)
          .sort((a, b) => b.name.length - a.name.length);
        const named = [];
        for (const m of tagged) {
          const re = new RegExp(`@${m.name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?=[\\s,.:;?!]|$)`, "ig");
          if (re.test(scan)) { named.push(m.id); scan = scan.replace(re, " "); }
        }
        if (named.length) body.bots = named;
      }
    }
    try {
      await MB.api("POST", `${base()}/ask`, body);
      ta.value = ""; ta.style.height = "auto";
      MB.quote?.take(`huddles:${S.id}`);
      MB.attach.clear("huddles", S.id);
      S.sel = new Set(); html.pick = "";
    } catch (err) { fail(err); }
    S.sending = false;
    html.thread = "";
    await loadPage();
    reload();
    if (!spoken) host?.querySelector("#hd-text")?.focus({ preventScroll: true });
  }
  function act(what, t) {
    switch (what) {
      case "menu": {
        const p = S.page;
        MB.menu(t, [{ label: "Spent", value: money(p?.spentUsd || 0), info: true },
          ...(p && MB.removal ? ["-", ...(p.status === "archived" ? [] : [{ label: "Archive", icon: "archive", onClick: () => MB.removal.archive("huddle", p.id, p.name) }]),
            { label: "Delete…", icon: "trash", danger: true, onClick: () => MB.removal.remove("huddle", p.id, p.name) }] : [])], { label: "Huddle options" });
        return;
      }
      case "decisions": S.decisions = !S.decisions; html.strip = ""; paint(); return;
      case "old": { const id = +t.dataset.aid; S.open.has(id) ? S.open.delete(id) : S.open.add(id); html.thread = ""; paint(); return; }
      case "go": case "settle": case "sprint": return void decide(what, t.dataset.aid);
      case "sprint-open": return void MB.rooms?.open?.(t.dataset.sid);
      case "pick": { const id = t.dataset.bid; S.sel.has(id) ? S.sel.delete(id) : S.sel.add(id); html.pick = ""; paint(); return; }
      case "listenbot": { const a = (S.page?.asks || []).find((x) => String(x.id) === t.dataset.aid); const x = (a?.answers || []).find((y) => String(y.botId) === t.dataset.bid); if (x?.line) MB.speech?.toggle?.(`huddle-${a.id}-${x.botId}`, `${x.name || nameOf(x.botId)}. ${MB.plainSrc(x.line, true)}`); return; }
      case "listen": { const a = (S.page?.asks || []).find((x) => String(x.id) === t.dataset.aid); if (a?.leadAnswer) MB.speech?.toggle?.(`huddle-${a.id}`, MB.plainSrc(a.leadAnswer, true)); return; }
      default:
    }
  }
  const grow = (el) => { el.style.height = "auto"; el.style.height = `${Math.min(el.scrollHeight, 140)}px`; };
  function wire(el) {
    if (el.dataset.hdWired) return;
    el.dataset.hdWired = "1";
    el.addEventListener("click", (e) => { const t = e.target.closest("[data-hd]"); if (t) act(t.dataset.hd, t); });
    el.addEventListener("submit", (e) => { if (e.target.closest("[data-hd-form]")) { e.preventDefault(); send(); } });
    el.addEventListener("input", (e) => { if (e.target.id === "hd-text") grow(e.target); });
    el.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing && e.target.id === "hd-text" && !matchMedia("(pointer: coarse)").matches) { e.preventDefault(); send(); }
    });
  }

  MB.view({
    id: "huddle", title: "Huddle", order: 41, nav: false, header: false, layout: "full", hideInBox: true,
    render(el) {
      host = el;
      Object.keys(html).forEach((k) => { if (k !== "side") html[k] = ""; });
      const hashId = idFromHash();
      if (hashId && hashId !== S.id) { S.id = hashId; S.page = null; S.missing = false; resetUi(); }
      shell(el);
      wire(el);
      paint();
      loadPage();
    },
  });

  // ---- the sidebar and the New Huddle door -----------------------------------------------
  MB.sidebarPart(paintSide);
  document.getElementById("hd-side").addEventListener("click", (e) => {
    const row = e.target.closest("[data-hid]");
    if (row) return void open(row.dataset.hid);
    if (e.target.closest('[data-hd="new"]')) openDialog(e.target.closest("button"));
  });
  MB.command({ id: "new-huddle", title: "New Huddle", note: "A standing group chat: one question, one answer", run: () => openDialog(null) });

  // ---- the New Huddle window --------------------------------------------------------------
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
    const main = bots.find((b) => b.primary);
    const el = document.createElement("div");
    el.className = "modal-backdrop";
    el.innerHTML = `<form class="modal hd-modal" role="dialog" aria-modal="true" aria-labelledby="hd-dlg-title" autocomplete="off" novalidate>
      <div class="modal-head"><h3 id="hd-dlg-title">New Huddle</h3><button type="button" class="modal-close icon-btn" data-d="close" title="Close" aria-label="Close">${I.x}</button></div>
      <div class="modal-body">
        <label class="mb-field">Name<input id="hd-name" autocomplete="huddle-name" maxlength="60" placeholder="e.g. Coaching business" /></label>
        <div class="mb-field"><span class="hd-flabel">Who is in it <span class="hint" id="hd-count"></span></span>
          <div class="hd-tiles" id="hd-tiles">${bots.map((b) => `<button type="button" class="hd-tile" data-bid="${esc(b.id)}" aria-pressed="false" style="--c:${esc(b.color || "#9aa0aa")}">${MB.avatarP(b, 40, { identity: true })}<span class="hd-tn ell">${esc(b.name)}</span><span class="hd-tl">Leads</span></button>`).join("")}</div>
          <span class="hint">Tap the Bots to bring in. The first one you tap leads the Huddle.</span></div>
        <div class="nb-error" id="hd-error" role="alert" hidden></div>
      </div>
      <div class="modal-foot"><button type="button" class="mb-btn" data-d="close">Cancel</button><button type="submit" class="mb-btn primary" id="hd-create">Create</button></div></form>`;
    document.body.appendChild(el);
    if (MB.pickSearch) MB.pickSearch(el.querySelector("#hd-tiles"), ".hd-tile");
    dlg = { el, ret: ret || document.activeElement, sel: main ? [main.id] : [], busy: false };
    const form = el.querySelector("form"), say = (t) => { const x = form.querySelector("#hd-error"); x.textContent = t; x.hidden = !t; };
    const sync = () => {
      form.querySelectorAll(".hd-tile").forEach((b) => { const i = dlg.sel.indexOf(b.dataset.bid); b.setAttribute("aria-pressed", String(i >= 0)); b.classList.toggle("on", i >= 0); b.classList.toggle("lead", i === 0); });
      form.querySelector("#hd-count").textContent = `${dlg.sel.length} of 8`;
    };
    sync();
    el.addEventListener("mousedown", (e) => { if (e.target === el) closeDialog(); });
    form.addEventListener("click", (e) => {
      if (e.target.closest("[data-d=close]")) return closeDialog();
      const t = e.target.closest(".hd-tile");
      if (!t) return;
      const id = t.dataset.bid, i = dlg.sel.indexOf(id);
      if (i >= 0) dlg.sel.splice(i, 1);
      else if (dlg.sel.length >= 8) return say("A Huddle has 8 Bots at most.");
      else dlg.sel.push(id);
      say(""); sync();
    });
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (dlg.busy) return;
      const name = form.querySelector("#hd-name").value.trim();
      if (!name) { say("Give the Huddle a name."); return void form.querySelector("#hd-name").focus(); }
      if (dlg.sel.length < 2) return say("Pick the lead and at least one more Bot.");
      dlg.busy = true; form.querySelector("#hd-create").disabled = true; say("");
      try {
        const h = await MB.api("POST", "/api/huddles", { name, lead: dlg.sel[0], members: [...dlg.sel] });
        closeDialog(false);
        await loadList();
        open(h.id);
      } catch (err) {
        say(MB.plain(err.message) || "That didn't work. Try again.");
        if (dlg) { dlg.busy = false; form.querySelector("#hd-create").disabled = false; }
      }
    });
    document.addEventListener("keydown", trapKeys, true);
    form.querySelector("#hd-name").focus();
  }
  function closeDialog(refocus = true) {
    if (!dlg) return;
    const { el, ret } = dlg;
    dlg = null;
    document.removeEventListener("keydown", trapKeys, true);
    el.remove();
    if (refocus && ret && ret.isConnected) try { ret.focus(); } catch { /* gone */ }
  }

  // ---- live updates and the public face ----------------------------------------------------
  MB.on("huddle", (e) => {
    reload();
    if (e && e.deleted && e.huddleId === S.id) { S.page = null; S.missing = true; paint(); return; }
    if (S.id && MB.state.view === "huddle" && (!e || !e.huddleId || e.huddleId === S.id)) soon("page", loadPage, 150);
  });
  MB.on("resync", () => { reload(); if (S.id && MB.state.view === "huddle") soon("page", loadPage, 150); });
  // A Bot changed (its face, name or state): redraw the side list and head. The thread and the chooser rebuild only when their words change (set() compares), so a live Bot event never swaps the buttons under a tap.
  MB.on("bot", () => soon("paint", () => { html.head = ""; paint(); }, 150)); // the side list compares itself (same()), so it is not forced
  MB.huddles = { list: () => live(), open: (id) => open(id), start: () => openDialog(document.activeElement), off: () => S.off };

  loadList();
})();
