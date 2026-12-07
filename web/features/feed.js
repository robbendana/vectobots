// Today feed: a short brief and a few cards about topics the owner chose to follow (plan: plans/2026-11-19-today-feed.md).
// - MB.feed.html() gives Today its feed section; Today asks again whenever the "feedData" event fires.
// - The server makes the cards: a topic and the brief are routines that ask a Bot for one card in a fixed shape.
// - The "Follow a topic" sheet (with the owner's feed prompt) lives here.
// Words on screen are plain and short on purpose: they have to translate cleanly into Spanish.
(() => {
  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      undo: "Undo",
      undone: "Undone.",
      noWork: "That didn't work. Try again.",
      briefYesterday: "Yesterday's brief",
      briefFrom: "Brief from {day}",
      briefMaking: "Making today's brief…",
      briefMake: "Make today's brief",
    },
    es: {
      undo: "Deshacer",
      undone: "Deshecho.",
      noWork: "No funcionó. Inténtalo de nuevo.",
      briefYesterday: "Resumen de ayer",
      briefFrom: "Resumen del {day}",
      briefMaking: "Preparando el resumen de hoy…",
      briefMake: "Preparar el resumen de hoy",
    },
  };

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es" (same as features/accounts.js). Callers escape any vars they pass in. ----
  const lang = () => {
    let l = "";
    try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = (T[lang()][key] ?? KT[lang()][key] ?? T.en[key] ?? KT.en[key] ?? key);
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };
  const S = {
    data: null, // GET /api/feed
    loaded: false,
    open: new Set(), // item ids whose details are open
    asked: new Set(), // "brief" or a topic id: asked just now, waiting for the card
    askedAt: new Map(), // the same keys -> when they were asked
    gaveUp: new Set(), // asked, but no card came in time
    sheet: null, // the Follow a topic sheet, or null
    page: {}, // topic id -> page number of its rows (3 rows a page)
  };
  const SOURCES = [
    { id: "news", name: "News sites", est: 0.005 },
    { id: "markets", name: "Markets", est: 0.003 },
    { id: "rates", name: "Exchange rates", est: 0.003 },
    { id: "x", name: "Posts on X", pro: true, est: 0.09 },
  ];
  const I = {
    down: `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4 6 4 4 4-4"/></svg>`,
    dots: `<svg width="18" height="18" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true"><circle cx="4" cy="10" r="1.6"/><circle cx="10" cy="10" r="1.6"/><circle cx="16" cy="10" r="1.6"/></svg>`,
    up: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m4 10 4-4 4 4"/></svg>`,
    left: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 3 5 8l5 5"/></svg>`,
    right: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 3 5 5-5 5"/></svg>`,
    plus: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" aria-hidden="true"><path d="M8 3v10M3 8h10"/></svg>`,
    link: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6.5 9.5a3 3 0 0 0 4.2 0l2-2a3 3 0 0 0-4.2-4.2l-.8.8M9.5 6.5a3 3 0 0 0-4.2 0l-2 2a3 3 0 0 0 4.2 4.2l.8-.8"/></svg>`,
    play: `<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M5.5 3.5v9l7-4.5z"/></svg>`,
    pic: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="3" width="12" height="10" rx="2"/><path d="m2.5 11.5 3.5-3.5 3 3 2-2 2.5 2.5"/></svg>`,
    post: `<svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 3.5h10v7H8l-3 2.5v-2.5H3z"/></svg>`,
    arrow: `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 8h10M9 4l4 4-4 4"/></svg>`,
  };

  // "Today 7:05 AM" in the owner's own time zone (the app's helper).
  const when = (ms) => (ms ? MB.when(ms) : "");
  const topicOf = (id) => (S.data?.topics || []).find((t) => t.id === id);
  const host = (u) => { try { return new URL(u).hostname.replace(/^www\./, ""); } catch { return u; } };

  async function load() {
    try {
      S.data = await MB.api("GET", "/api/feed");
      S.loaded = true;
      // A card that arrived ends the "asked" mark for its topic.
      for (const it of S.data.items) S.asked.delete(it.kind === "brief" ? "brief" : it.topicId);
      for (const t of S.data.topics) if (!t.running && S.asked.has(t.id) && (t.lastRunAt || 0) < Date.now() - 20000) S.asked.delete(t.id);
      if (!S.data.brief.running && S.asked.has("brief") && (S.data.brief.lastRunAt || 0) < Date.now() - 20000) { S.asked.delete("brief"); if (Date.now() - (S.askedAt.get("brief") || 0) > 20000) S.gaveUp.add("brief"); }
    } catch { S.loaded = S.loaded || false; }
    watchAsked();
    MB._emit?.({ type: "feedData" });
  }
  // While a card is "asked" (Working on it), look again every 5 s, so a run that ended without a card (no event) can never leave the mark stuck.
  // After 3 minutes the mark is dropped and the card says it could not be made.
  const ASK_LIMIT = 180000;
  let watching = null;
  function watchAsked() {
    if (!S.asked.size) { if (watching) { clearTimeout(watching); watching = null; } return; }
    if (watching) return;
    watching = setTimeout(() => {
      watching = null;
      const now = Date.now();
      for (const k of S.asked) if (!S.askedAt.has(k)) S.askedAt.set(k, now);
      for (const [k, at] of [...S.askedAt]) if (now - at > ASK_LIMIT) { S.asked.delete(k); S.askedAt.delete(k); S.gaveUp.add(k); }
      if (S.asked.size) load(); else MB._emit?.({ type: "feedData" });
    }, 5000);
  }
  MB.on("feed", load);
  MB.on("routines", load);
  // Today asks us only while it is open; load once when the app starts too, so the first paint has the cards.
  addEventListener("DOMContentLoaded", () => setTimeout(load, 400));
  setTimeout(load, 800);

  // ---- the section on Today -----------------------------------------------------------
  const face = (botId, size = 24) => { const b = MB.bot(botId); return b ? MB.avatarP(b, size, { identity: true }) : ""; };
  // The brief keeps the Bot's face and name. A topic card's top line is the topic and the time; the Bot is named inside the details.
  const who = (it) => `${face(it.botId)}<span class="fd-who"><b>${esc(MB.bot(it.botId)?.name || "Bot")}</b> · ${esc(when(it.at))}</span>`;
  const topicTop = (it) => `<span class="fd-who"><b>${esc(topicOf(it.topicId)?.title || "Topic")}</b> · ${esc(when(it.at))}</span>`;
  const failedLine = (on) => (on ? `<p class="fd-wait" role="status">Could not refresh. Try again.</p>` : "");
  const menuBtn = (id) => `<button type="button" class="fd-more" data-fd="menu" data-id="${esc(id)}" aria-label="More" aria-haspopup="menu">${I.dots}</button>`;

  function sourcesBlock(it) {
    if (!it.sources?.length && !it.messageId) return "";
    const on = S.open.has(it.id);
    return `<button type="button" class="fd-fold" data-fd="fold" data-id="${it.id}" aria-expanded="${on}">${on ? "Hide details" : "Show details and sources"}${I.down}</button>
      ${on ? `<div class="fd-detail">${it.kind === "topic" ? `<p class="fd-by">Made by ${esc(MB.bot(it.botId)?.name || "a Bot")}</p>` : ""}${it.sources.length ? `<ul>${it.sources.map((u) => `<li><a href="${esc(u)}" target="_blank" rel="noopener noreferrer">${esc(host(u))}</a></li>`).join("")}</ul>` : `<p>No sources were given.</p>`}</div>` : ""}`;
  }

  // Today's brief: only a real brief (the server lists one only when the Make-the-brief run stored it as a brief). One from an earlier day is shown as
  // that day's, with the way to make today's. The brief is made here, on this card, never in a chat.
  const sameDay = (a, b) => new Date(a).toDateString() === new Date(b).toDateString();
  const dayWord = (ms) => (sameDay(ms, Date.now() - 864e5) ? t("briefYesterday") : t("briefFrom", { day: new Date(ms).toLocaleDateString(lang() === "es" ? "es-MX" : undefined, { weekday: "short", day: "numeric", month: "short" }) }));
  // The server's ready-made brief lines are the app's own words (translated); a Bot's words stay as written.
  const READY = new Set(["Nothing new for today's brief.", "Follow a topic below to fill it with what is new."]);
  function briefCard() {
    const d = S.data, it = d.items.find((x) => x.kind === "brief");
    const asked = S.asked.has("brief") || d.brief.running;
    if (it) {
      const stale = !sameDay(it.at, Date.now());
      return `<article class="fd-card fd-brief${stale ? " fd-stale" : ""}" data-fk="fd-brief">
        <div class="fd-top">${who(it)}${menuBtn("brief")}</div>
        ${stale ? `<p class="fd-old">${esc(dayWord(it.at))}</p>` : ""}
        <ul class="fd-lines">${(it.lines || []).map((l) => `<li class="${l.label ? "" : "lead"}">${l.label ? `<span class="fd-k">${esc(l.label)}</span>` : ""}<span class="fd-v">${READY.has(l.text) ? esc(l.text) : MB.u(l.text)}</span></li>`).join("")}</ul>
        ${asked ? `<p class="fd-wait" role="status">${esc(t("briefMaking"))}</p>` : failedLine(d.brief.failed || S.gaveUp.has("brief"))}
        ${stale && !asked ? `<div class="fd-btns"><button type="button" class="mb-btn primary" data-fd="brief-run">${esc(t("briefMake"))}</button></div>` : ""}
        ${sourcesBlock(it)}
      </article>`;
    }
    return `<article class="fd-card fd-empty" data-fk="fd-brief">
      <p class="fd-h">${asked ? "Making your brief…" : "A short brief of what matters today"}</p>
      <p class="fd-sub">${asked ? "A Bot is working on it. It appears here when it is ready." : "Three short lines, from what your Bots know about you and the topics you follow."}</p>
      ${asked ? "" : failedLine(d.brief.failed || S.gaveUp.has("brief"))}
      <div class="fd-btns"><button type="button" class="mb-btn primary" data-fd="brief-run" ${asked ? "disabled" : ""}>${asked ? "Working on it…" : "Make my brief"}</button>
      <button type="button" class="mb-btn" data-fd="follow">Follow a topic</button></div>
    </article>`;
  }

  // A topic is a panel (Hark's style): a header you tap to fold, one line (the headline bright, the rest quiet),
  // and a few inset rows, three a page. Rows come from the card (`rows`); older cards show their sources instead.
  const PAGE = 3;
  // Glow B: a panel breathes three times the first time it is shown, then keeps a still soft ring. Which cards were shown is kept in this browser.
  const FIRST = {};
  document.addEventListener("animationend", (e) => { if (e.animationName !== "fd-glow-o") return; const k = e.target.closest?.(".fd-panel")?.dataset.fk || ""; const m = /^fd-(\d+)$/.exec(k); if (m) SEEN.add(Number(m[1])); e.target.closest(".fd-panel")?.classList.remove("fd-fresh"); });
  const SEEN = (() => { let a = []; try { a = JSON.parse(localStorage.getItem("mb-feed-seen") || "[]"); } catch {} const set = new Set(a); const save = () => { try { localStorage.setItem("mb-feed-seen", JSON.stringify([...set].slice(-60))); } catch {} }; const add = set.add.bind(set); set.add = (v) => { add(v); save(); return set; }; return set; })();
  // The Bot picks the panel's colour from the topic or brand (the card's COLOR line: Coca-Cola red, X black, McDonald's red).
  // No colour, or a bad one: a fixed list, so a panel still has its own colour.
  const HUES = ["#2f6fe4", "#7c4fd6", "#0f8b8d", "#a8479a", "#4a55c8", "#5b6b7d"];
  const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const lum = (rgb) => { const [r, g, b] = rgb.map((v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  // The colour used for words (the topic name, links): the brand colour pulled toward the page text until it reads at 4.5 to 1.
  const readable = (hex, bg, ink) => { const c = hexRgb(hex); for (let t = 0; t <= 20; t++) { const m = c.map((v, i) => Math.round(v + (ink[i] - v) * (t / 20))); if (ratio(m, bg) >= 4.5) return `rgb(${m.join(",")})`; } return `rgb(${ink.join(",")})`; };
  // The Bot's colour for the topic; if it did not choose one, the colour of the Bot that makes the panel; then the plain list.
  const hex = (c) => /^#[0-9a-f]{6}$/i.test(c || "");
  const brandOf = (it, i) => {
    if (hex(it.color)) return it.color;
    const b = MB.bot(it.botId);
    return hex(b?.color) ? b.color : HUES[i % HUES.length];
  };
  const lift = (hex) => (lum(hexRgb(hex)) < 0.12 ? "#8d939c" : hex); // a black brand glows grey on a dark page
  const accentStyle = (hex) => `--ac:${hex};--acd:${lift(hex)};--acn-l:${readable(hex, [255, 255, 255], [28, 27, 25])};--acn-d:${readable(hex, [26, 26, 24], [242, 239, 233])}`;
  // "2026-11-21" as Today, Yesterday, a weekday, or "21 Nov", in the owner's own time zone.
  const dayLabel = (iso) => {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso || "");
    if (!m) return "";
    const ms = Date.UTC(+m[1], +m[2] - 1, +m[3], 12), diff = MB.zone.dayNo(Date.now()) - Math.floor(ms / 86400000);
    if (diff === 0) return "Today";
    if (diff === 1) return "Yesterday";
    if (diff > 1 && diff < 7) return MB.zone.fmt({ weekday: "long" }, ms);
    return MB.zone.fmt({ day: "numeric", month: "short" }, ms);
  };
  const dot = (h) => (h && !/[.!?…]$/.test(h.trim()) ? h.trim() + "." : h);
  const picUrl = (n) => (n ? `/api/feed/pic/${encodeURIComponent(n)}` : "");
  // A card's rows as the page draws them. The server keeps the kinds simple (link, video, post); "extra" is a tag, a length or a view count.
  const rowsOf = (it) => (it.rows?.length ? it.rows : (it.sources || []).map((u) => ({ kind: "link", title: host(u), source: host(u), url: u }))).map((r) => ({
    kind: r.kind || "link", title: r.title, source: r.source, url: /^https?:\/\//i.test(r.url || "") ? r.url : "", text: r.text, day: dayLabel(r.day),
    img: picUrl(r.img), fav: picUrl(r.fav),
    tag: r.kind === "link" || !r.kind ? r.extra : "", dur: r.kind === "video" ? r.extra : "", views: r.kind === "post" ? String(r.extra || "").replace(/\s*views?$/i, "") : "",
  }));
  // Three kinds of row on one shape: title, picture on the right (no picture, no box), one grey line. A link, a video (play mark
  // and length) and a post (a quote with a rule in the panel colour).
  const fav = (r) => (r.fav ? `<img class="fd-fav" src="${esc(r.fav)}" alt="" loading="lazy" width="16" height="16">` : `<span class="fd-fav fd-fav0" aria-hidden="true">${I.link}</span>`);
  // One second line for every kind: favicon and source on the left, the day on the right edge.
  const meta = (r, icon) => `<span class="fd-rs">${icon || fav(r)}<span class="fd-rn">${esc([r.source, r.tag].filter(Boolean).join(" · "))}</span><span class="fd-day">${esc(r.day || "")}</span></span>`;
  const wrapA = (r, inner, cls) => `<li><${r.url ? `a href="${esc(r.url)}" target="_blank" rel="noopener noreferrer"` : "div"} class="fd-row ${cls}">${inner}</${r.url ? "a" : "div"}></li>`;
  const pic = (r, cls) => (r.img ? `<span class="${cls}"><img src="${esc(r.img)}" alt="" loading="lazy"></span>` : "");
  // Pictures are always on the right (a wide picture fills the row). No picture, no box.
  const rowHtml = (r) => {
    const k = r.kind || "link";
    if (k === "video") return wrapA(r, `<span class="fd-rt">${MB.u(r.title)}</span>${r.img ? `<span class="fd-tn fd-vid"><img src="${esc(r.img)}" alt=""><span class="fd-play">${I.play}</span>${r.dur ? `<span class="fd-dur">${esc(r.dur)}</span>` : ""}</span>` : ""}${meta({ ...r, tag: r.img ? "" : r.dur }, r.img ? "" : `<span class="fd-play fd-play-s">${I.play}</span>`)}`, "fd-link");
    if (k === "post") return wrapA(r, `<span class="fd-rt fd-q">${MB.u(r.text || "")}</span>${meta({ ...r, source: `${r.title}${r.views ? ` · ${r.views} views` : ""}`, tag: "" }, I.post)}`, "fd-link fd-postrow");
    return wrapA(r, `<span class="fd-rt">${MB.u(r.title)}</span>${pic(r, "fd-tn")}${meta(r)}`, "fd-link");
  };
  const stackFav = (rows) => { const f = [...new Set(rows.map((r) => r.fav).filter(Boolean))].slice(0, 3); return f.length ? `<span class="fd-stackf" aria-hidden="true">${f.map((u) => `<img src="${esc(u)}" alt="" width="28" height="28">`).join("")}</span>` : ""; };
  // The panel being made: tap, and it is cooked from scratch. Stage 0 looks, 1 reads, 2 writes, 3 is done (the normal panel).
  const STEPS = ["Finding", "Reading", "Writing"];
  // A topic with no card yet, being made: the same panel in grey shapes, with steps (finding while the Bot looks, reading once it runs).
  function cookPanel(t, stage) {
    const bar = (w) => `<span class="fd-sk" style="width:${w}"></span>`;
    return `<article class="fd-panel fd-cook" data-fk="fd-cook-${esc(t.id)}" aria-busy="true">
      <div class="fd-ph"><span class="fd-stackf"><span class="fd-skc"></span></span><span class="fd-pt">${MB.u(t.title)}</span>${menuBtn(`q:${t.id}`)}</div>
      <ol class="fd-steps" role="status" aria-label="Making this panel">${STEPS.map((x, i) => `<li class="${i < stage ? "done" : i === stage ? "now" : ""}"><i></i>${x}</li>`).join("")}</ol>
      <div class="fd-lead fd-leadsk">${bar("86%")}${bar("58%")}</div>
      <ul class="fd-rows">${[0, 1, 2].map(() => `<li><div class="fd-row"><span class="fd-rt">${bar("92%")}${bar("60%")}</span><span class="fd-tn fd-skb"></span><span class="fd-rs">${bar("40%")}</span></div></li>`).join("")}</ul>
      <div class="fd-pager"><span class="fd-count">Making this panel</span></div>
    </article>`;
  }
  // A topic with nothing to show: the same panel, quiet.
  function quietPanel(t) {
    const msg = t.failed ? "Could not refresh. Try again." : t.enabled ? "Nothing new yet" : "Paused";
    return `<article class="fd-panel fd-quietp" data-fk="fdq-${esc(t.id)}">
      <div class="fd-ph"><span class="fd-pt">${MB.u(t.title)}</span>${menuBtn(`q:${t.id}`)}</div>
      <div class="fd-rows fd-qmsg"><p class="fd-h">${esc(msg)}</p><p class="fd-sub">${t.failed ? "The Bot could not reach it. It will try again later." : "A card appears here when something new is found."}</p></div>
      <div class="fd-pager"><span class="fd-count">${t.enabled ? "Checked on schedule" : "Not checked"}</span></div>
    </article>`;
  }
  function topicCard(it) {
    const asked = S.asked.has(it.topicId), id = it.topicId;
    const title = topicOf(id)?.title || "Topic";
    const rows = rowsOf(it), pages = Math.max(1, Math.ceil(rows.length / PAGE));
    const pg = Math.min(S.page[id] || 0, pages - 1), from = pg * PAGE, to = Math.min(rows.length, from + PAGE);
    const hue = brandOf(it, Math.max(0, (S.data?.topics || []).findIndex((t) => t.id === id)));
    let fresh = !SEEN.has(it.id) && (Date.now() - (FIRST[it.id] ||= Date.now())) < 20000; // new for 20 s at most; marked seen when the three breaths end
    if (!fresh && !SEEN.has(it.id)) SEEN.add(it.id); // the 20 s are over: it will not breathe again on the next visit
    return `<article class="fd-panel${fresh ? " fd-fresh" : ""}" data-fk="fd-${it.id}" style="${accentStyle(hue)}">
      <div class="fd-ph">${stackFav(rows)}<span class="fd-pt">${MB.u(title)}</span>${menuBtn(`t:${it.id}`)}</div>
      <p class="fd-lead"><span class="b">${MB.u(dot(it.headline || ""))}</span> ${MB.u(it.summary || "")}</p>
      <ul class="fd-rows">${rows.slice(from, to).map(rowHtml).join("")}</ul>
      ${asked ? `<p class="fd-wait" role="status">Looking for something new…</p>` : failedLine(topicOf(id)?.failed)}
      <div class="fd-pager"><span class="fd-count">${rows.length > PAGE ? `${from + 1}–${to} of ${rows.length}` : rows.length === 1 ? "1 item" : `${rows.length} items`}</span>
        ${rows.length > PAGE ? `<button type="button" class="fd-pg" data-fd="page" data-id="${esc(id)}" data-d="-1" aria-label="Previous" ${pg === 0 ? "disabled" : ""}>${I.left}</button><button type="button" class="fd-pg" data-fd="page" data-id="${esc(id)}" data-d="1" aria-label="Next" ${pg >= pages - 1 ? "disabled" : ""}>${I.right}</button>` : ""}</div>
    </article>`;
  }

  // Topics that have no card yet (just started, or nothing new): one quiet row each, so the owner sees they are followed.
  function waitingRows() {
    const have = new Set(S.data.items.filter((i) => i.kind === "topic").map((i) => i.topicId));
    return S.data.topics.filter((t) => !have.has(t.id)).map((t) => (S.asked.has(t.id) || t.running ? cookPanel(t, t.running ? 1 : 0) : quietPanel(t))).join("");
  }

  // The overnight thinking note: one card with its first line and a way to read it.
  // A note link ([[Projects/Launch/Plan]]) reads as the note's name on the card; a list mark at the start goes.
  const plainLinks = (t) => String(t || "").replace(/\[\[([^\]|]+)(?:\|([^\]]+))?\]\]/g, (_, a, l) => l || a.split("/").pop()).replace(/^\s*[-*]\s+/, "");
  function dreamCard() {
    const it = S.data.items.find((x) => x.kind === "dream");
    if (!it) return "";
    return `<article class="fd-card fd-dream" data-fk="fd-dream">
      <h3 class="fd-title">${it.headline ? MB.u(it.headline) : "What I thought about overnight"}</h3>
      <p class="fd-text">${MB.u(plainLinks(it.summary))}</p>
      <p class="fd-who">${MB.u((it.lines || [])[0] || "")}</p>
      <div class="fd-btns"><button type="button" class="mb-btn" data-fd="dream-open" data-id="${esc(it.path || "")}">Read it</button>${it.dream ? `<button type="button" class="mb-btn" data-fd="dream-undo" data-id="${esc(String(it.dream))}">${esc(t("undo"))}</button>` : ""}</div>
    </article>`;
  }

  function html() {
    if (!S.loaded || !S.data) return "";
    const d = S.data;
    const cards = d.items.filter((i) => i.kind === "topic");
    const rows = waitingRows();
    const any = d.items.length > 0;
    return `<section class="fd" data-fk="fd" >
      <div class="wt-head"><h2>Today's brief</h2></div>
      ${briefCard()}
      ${dreamCard()}
      ${cards.length || rows ? `<div class="wt-head"><h2>From topics you follow</h2></div>
        <div class="fd-stack">${cards.map(topicCard).join("")}${rows}</div>` : ""}
      <div class="fd-foot"><button type="button" class="fd-new" data-fd="follow">${I.plus}<span>Follow a topic</span></button>${d.topics.length ? `<button type="button" class="fd-new fd-yt" data-fd="manage">Your topics (${d.topics.length})${I.arrow}</button>` : ""}</div>
    </section>`;
  }

  // ---- actions ------------------------------------------------------------------------
  const post = (m, p, b) => MB.api(m, p, b).catch((e) => { MB.toast(e.message || "Couldn't do that.", { kind: "error" }); throw e; });
  async function runBrief() {
    S.asked.add("brief"); S.askedAt.set("brief", Date.now()); S.gaveUp.delete("brief"); watchAsked(); MB._emit?.({ type: "feedData" });
    try { await post("POST", "/api/feed/brief/run"); } catch { S.asked.delete("brief"); S.askedAt.delete("brief"); MB._emit?.({ type: "feedData" }); }
  }
  async function runTopic(id) {
    S.asked.add(id); MB._emit?.({ type: "feedData" });
    try { await post("POST", `/api/feed/topics/${id}/run`); } catch { S.asked.delete(id); MB._emit?.({ type: "feedData" }); }
  }
  async function drop(id) { try { await post("DELETE", `/api/feed/items/${id}`); } catch {} }
  async function stop(id) {
    const t = topicOf(id);
    if (!(await MB.confirm({ title: `Stop following ${t?.title || "this topic"}?`, body: "Its card goes away. Nothing else is deleted.", ok: "Stop following", danger: true }))) return;
    try { await post("DELETE", `/api/feed/topics/${id}`); MB.toast("Stopped."); } catch {}
  }

  function openMenu(btn, id) {
    const rows = [];
    if (id === "brief") {
      const on = !!S.data.brief.on;
      rows.push({ label: "Make a new brief", onClick: runBrief });
      rows.push({ label: on ? "Every morning" : "Only when I tap", value: on ? "On" : "Off", onClick: async () => { try { await post("PUT", "/api/feed/brief", { on: !on }); MB.toast(on ? "The brief is made only when you tap." : "The brief is made every morning."); } catch {} } });
      const it = S.data.items.find((x) => x.kind === "brief");
      if (it) rows.push({ label: "Hide this brief", onClick: () => drop(it.id) });
    } else if (id.startsWith("t:")) {
      const it = S.data.items.find((x) => x.id === +id.slice(2));
      if (it) {
        rows.push({ label: "Look again now", onClick: () => runTopic(it.topicId) });
        rows.push({ label: "Hide this card", onClick: () => drop(it.id) });
        rows.push({ label: "Stop following", danger: true, onClick: () => stop(it.topicId) });
      }
    } else if (id.startsWith("q:")) {
      const tid = id.slice(2), t = topicOf(tid);
      rows.push({ label: "Look now", onClick: () => runTopic(tid) });
      rows.push({ label: t?.enabled ? "Pause" : "Resume", onClick: async () => { try { await post("PUT", `/api/feed/topics/${tid}`, { enabled: !t?.enabled }); } catch {} } });
      rows.push({ label: "Stop following", danger: true, onClick: () => stop(tid) });
    }
    if (rows.length) MB.menu(btn, rows, { label: "Feed options" });
  }

  // ---- the Follow a topic sheet -------------------------------------------------------
  // A saved search key (Apps > Web search) also lets a Bot follow topics: say whose key it is. Words in English and Mexican Spanish.
  const KT = {
    en: {
      usesKey: "Uses your {provider} key. You pay the provider directly.",
      needSearch: "A Bot needs to be able to search the web to find new things. If it cannot, you will see \"Nothing new yet\". Saving a search key in Apps also works.",
    },
    es: {
      usesKey: "Usa tu clave de {provider}. Le pagas directamente al proveedor.",
      needSearch: "Un Bot necesita poder buscar en la web para encontrar novedades. Si no puede, verás \"Nada nuevo todavía\". Guardar una clave de búsqueda en Apps también sirve.",
    },
  };
  const keyLine = (botId) => {
    const k = S.data?.search;
    if (k && k.on && k.provider && (k.bots || []).includes(botId)) return `<p class="fd-sub fd-usekey">${esc(t("usesKey", { provider: k.provider }))}</p>`;
    return `<p class="fd-sub">${esc(t("needSearch"))}</p>`;
  };
  const monthly = (src, perDay) => {
    const s = SOURCES.find((x) => x.id === src) || SOURCES[0];
    const v = s.est * (src === "x" ? 1 : perDay) * 30;
    return v < 1 ? `About $${(Math.round(v * 10) / 10).toFixed(2)} a month` : `About $${Math.round(v)} a month`;
  };
  function openSheet(manage) {
    const bots = MB.bots().filter((b) => !b.paused);
    S.sheet = { title: "", source: "news", perDay: 1, bot: (bots.find((b) => b.primary) || bots[0])?.id || null, prompt: S.data?.prompt ?? "", error: "", busy: false, manage: !!manage, more: false };
    draw();
  }
  function closeSheet() { S.sheet = null; draw(); }
  function draw() {
    let el = document.getElementById("fd-sheet");
    const s = S.sheet;
    if (!s) { el?.remove(); return; }
    if (!el) { el = document.createElement("div"); el.id = "fd-sheet"; document.body.appendChild(el); }
    const keep = { t: el.querySelector("#fd-title")?.value, p: el.querySelector("#fd-prompt")?.value };
    if (keep.t != null) s.title = keep.t;
    if (keep.p != null) s.prompt = keep.p;
    const topics = S.data?.topics || [];
    const bots = MB.bots().filter((b) => !b.paused);
    el.innerHTML = `<div class="mk-scrim" data-fd="close"><div class="mk-win fd-win" role="dialog" aria-modal="true" aria-labelledby="fd-h">
      <div class="mk-winh"><h2 id="fd-h">${s.manage ? "Your topics" : "Follow a topic"}</h2><button type="button" class="mb-btn ghost" data-fd="close" aria-label="Close">✕</button></div>
      ${s.manage ? `<div class="fd-list">${topics.length ? topics.map((t) => `<div class="fd-li"><span class="fd-qt"><b>${MB.u(t.title)}</b><small>${esc(SOURCES.find((x) => x.id === t.source)?.name || "")} · ${t.perDay === 2 ? "Twice a day" : "Once a day"}${t.enabled ? "" : " · Paused"}</small></span><button type="button" class="mb-btn" data-fd="stop" data-id="${esc(t.id)}">Stop</button></div>`).join("") : `<p class="fd-sub">You follow nothing yet.</p>`}</div>
        <div class="mk-go"><button type="button" class="mb-btn primary" data-fd="new">Follow a topic</button></div>` : `
      <p class="fd-sub">Your Bots watch it and add what matters to Today.</p>
      <label for="fd-title">What should they follow?</label>
      <input id="fd-title" class="fd-input" maxlength="120" autocomplete="off" placeholder="Open AI models" value="${esc(s.title)}">
      <div class="mk-lab">Source</div>
      <div class="fd-chips" role="radiogroup" aria-label="Source">${SOURCES.map((x) => `<button type="button" role="radio" aria-checked="${s.source === x.id}" class="fd-chip ${s.source === x.id ? "on" : ""}" data-fd="src" data-id="${x.id}">${x.name}${x.pro ? ` <small>Pro</small>` : ""}</button>`).join("")}</div>
      <button type="button" class="fd-fold" data-fd="more" aria-expanded="${s.more}">Options${I.down}</button>
      ${s.more ? `<div class="fd-opts">
        ${s.source === "x" ? `<p class="fd-sub">Posts on X are looked at once a day. Each post read has a price.</p>` : `<div class="mk-lab">How often</div><div class="fd-chips" role="radiogroup" aria-label="How often"><button type="button" role="radio" aria-checked="${s.perDay === 1}" class="fd-chip ${s.perDay === 1 ? "on" : ""}" data-fd="per" data-id="1">Once a day</button><button type="button" role="radio" aria-checked="${s.perDay === 2}" class="fd-chip ${s.perDay === 2 ? "on" : ""}" data-fd="per" data-id="2">Twice a day</button></div>`}
        <div class="mk-lab">Which Bot</div><div class="mk-picks">${bots.slice(0, 8).map((b) => `<button type="button" class="mk-pick ${s.bot === b.id ? "on" : ""}" data-fd="bot" data-id="${esc(b.id)}" style="--c:${esc(b.color)}">${MB.avatarP(b, 22)}${esc(b.name)}</button>`).join("")}</div>
        <label for="fd-prompt">How should your feed read?</label>
        <textarea id="fd-prompt" class="fd-input" rows="3" maxlength="1000" placeholder="${esc(S.data?.defaultPrompt || "")}">${esc(s.prompt)}</textarea>
        <p class="fd-sub">This applies to every card and the brief. Leave it empty to use the default.</p></div>` : ""}
      <div class="fd-cost"><span>Estimated cost</span><span class="num">${esc(/-sub$/.test(MB.bot(s.bot)?.provider || "") && s.source !== "x" ? "Included in your plan" : monthly(s.source, s.perDay))}</span></div>
      ${keyLine(s.bot)}
      ${s.error ? `<p class="mk-err" role="alert">${esc(s.error)}</p>` : ""}
      <div class="mk-go fd-go"><button type="button" class="mb-btn primary" data-fd="start" ${s.busy ? "disabled" : ""}>${s.busy ? "Starting…" : "Start following"}</button><button type="button" class="mb-btn" data-fd="close">Cancel</button></div>`}
    </div></div>`;
    if (!s.manage && keep.t == null) el.querySelector("#fd-title")?.focus();
  }
  async function start() {
    const s = S.sheet; if (!s) return;
    const el = document.getElementById("fd-sheet");
    s.title = el?.querySelector("#fd-title")?.value ?? s.title;
    const p = el?.querySelector("#fd-prompt");
    if (p) s.prompt = p.value;
    if (!s.title.trim()) { s.error = "Say what to follow."; return draw(); }
    s.busy = true; s.error = ""; draw();
    try {
      if (s.more && s.prompt !== (S.data?.prompt ?? "")) await MB.api("PUT", "/api/feed/prompt", { prompt: s.prompt });
      const t = await MB.api("POST", "/api/feed/topics", { title: s.title.trim(), source: s.source, per_day: s.perDay, bot_id: s.bot });
      if (t?.id) S.asked.add(t.id);
      S.sheet = null; draw();
      MB.toast("Following. The first card appears here soon.");
      load();
    } catch (err) { s.busy = false; s.error = err.message || "Couldn't start it."; draw(); }
  }

  // ---- events -------------------------------------------------------------------------
  document.addEventListener("click", (e) => {
    const btn = e.target.closest("[data-fd]");
    if (!btn) return;
    const k = btn.dataset.fd, id = btn.dataset.id;
    if (k === "close") { if (btn.classList.contains("mk-scrim") && e.target !== btn) return; return void closeSheet(); }
    if (k === "page") { S.page[id] = Math.max(0, (S.page[id] || 0) + +btn.dataset.d); return void MB._emit?.({ type: "feedData" }); }
    if (k === "brief-run") return void runBrief();
    if (k === "dream-open") return void MB.notes?.open(id);
    if (k === "dream-undo") {
      btn.disabled = true;
      return void MB.api("POST", "/api/dream/undo", { id: +id }).then(
        (r) => { MB.toast(r.message || t("undone")); load(); },
        (err) => { btn.disabled = false; MB.toast(err.message || t("noWork")); },
      );
    }
    if (k === "follow") return void openSheet(false);
    if (k === "manage") return void openSheet(true);
    if (k === "new") { const keep = S.sheet; openSheet(false); return void (keep && 0); }
    if (k === "menu") return void openMenu(btn, id);
    if (k === "fold") { const n = +id; S.open[S.open.has(n) ? "delete" : "add"](n); return void MB._emit?.({ type: "feedData" }); }
    if (k === "stop") { closeSheet(); return void stop(id); }
    if (!S.sheet) return;
    if (k === "src") { S.sheet.source = id; if (id === "x") S.sheet.perDay = 1; return void draw(); }
    if (k === "per") { S.sheet.perDay = +id; return void draw(); }
    if (k === "bot") { S.sheet.bot = id; return void draw(); }
    if (k === "more") { S.sheet.more = !S.sheet.more; return void draw(); }
    if (k === "start") return void start();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && S.sheet) closeSheet();
    else if (e.key === "Enter" && S.sheet && !S.sheet.manage && e.target.id === "fd-title") { e.preventDefault(); start(); }
  });

  // Today puts the feed above its start tiles once there is something to read.
  const has = () => !!S.data?.items?.length;
  MB.feed = { html, load, openSheet, has };
})();
