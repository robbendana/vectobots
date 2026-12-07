// Feature: read aloud. A speaker button under each Bot reply plays it as speech.
// The voice runs on the server (Piper, see server/src/features/speech.rs). The button shows
// only when the server says a voice is installed. Click again to stop.
(() => {
  "use strict";

  // Two players take turns: the next piece is loaded in the idle one while the current one plays,
  // so there is no loading gap between pieces.
  const players = [new Audio(), new Audio()];
  players.forEach((p) => (p.preload = "auto"));
  const player = players[0];
  let fetching = null;  // AbortController for the pieces being fetched
  const LOOKAHEAD = 2;  // pieces rendered ahead of the one playing
  let job = 0;          // bumps on every start and stop; an old job sees it and quits
  let activeId = null;  // message id being read
  let state = "";       // "", "loading" or "playing"

  // A tiny silent WAV. Playing it inside the click unlocks audio on phones,
  // so the real speech can start later, after the server answers.
  const SILENT = (() => {
    const n = 800, b = new Uint8Array(44 + n * 2), v = new DataView(b.buffer);
    const s = (o, t) => [...t].forEach((c, i) => (b[o + i] = c.charCodeAt(0)));
    s(0, "RIFF"); v.setUint32(4, 36 + n * 2, true); s(8, "WAVEfmt "); v.setUint32(16, 16, true);
    v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, 8000, true); v.setUint32(28, 16000, true);
    v.setUint16(32, 2, true); v.setUint16(34, 16, true); s(36, "data"); v.setUint32(40, n * 2, true);
    let bin = ""; b.forEach((x) => (bin += String.fromCharCode(x)));
    return "data:audio/wav;base64," + btoa(bin);
  })();

  // The reply as plain words: rendered text, code blocks left out.
  function replyText(row) {
    // A feature that knows the full text (a clipped group message) answers first.
    for (const src of MB.speechSources || []) { const t = src(row); if (t) return t; }
    const bubble = row.querySelector(".bubble");
    if (!bubble) return "";
    const c = bubble.cloneNode(true);
    c.querySelectorAll("pre").forEach((e) => e.replaceWith(" "));
    c.querySelectorAll(".err-detail, .tech-fold, .cut-mark").forEach((e) => e.remove()); // "Show details" is not read aloud
    c.querySelectorAll(".from").forEach((e) => e.remove()); // the name above a message in a group chat or Sprint
    c.querySelectorAll("p,li,h1,h2,h3,h4,h5,h6,blockquote,tr,br,div").forEach((e) => e.append("\n"));
    return c.textContent.replace(/[ \t]+/g, " ").replace(/\n\s*\n+/g, "\n").trim();
  }

  // Small pieces, one to three short sentences each (about 25 words at most), so the voice renders
  // each one in a couple of seconds and the next is always ready before the current one ends.
  // The first piece is a single short sentence so speech starts fast.
  const FIRST_MAX = 130, PIECE_MAX = 170;
  function chunks(text) {
    // Whole sentences. A long sentence is cut at commas or other pauses, then at spaces.
    const sentences = [];
    const parts = text.match(/[^.!?\n]+[.!?]*["')\]]*\s*|\n+/g) || [text];
    for (let p of parts) {
      p = p.trim();
      while (p.length > PIECE_MAX) {
        let at = Math.max(p.lastIndexOf(", ", PIECE_MAX), p.lastIndexOf("; ", PIECE_MAX), p.lastIndexOf(": ", PIECE_MAX));
        if (at < 40) at = p.lastIndexOf(" ", PIECE_MAX);
        if (at < 40) at = PIECE_MAX;
        sentences.push(p.slice(0, at + 1).trim());
        p = p.slice(at + 1).trim();
      }
      if (p) sentences.push(p);
    }
    const out = []; let cur = "";
    for (const sent of sentences) {
      const max = out.length ? PIECE_MAX : FIRST_MAX;
      if (cur && cur.length + 1 + sent.length > max) { out.push(cur); cur = ""; }
      cur = cur ? cur + " " + sent : sent;
      if (!out.length && cur.length >= FIRST_MAX * 0.6) { out.push(cur); cur = ""; }
    }
    if (cur.trim()) out.push(cur);
    return out.filter((x) => x.trim());
  }

  async function fetchChunk(text, lang, signal) {
    const res = await fetch("/api/speech", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(lang ? { text, lang } : { text }),
      signal,
    });
    if (!res.ok) {
      const d = await res.json().catch(() => ({}));
      throw new Error(d.error || `HTTP ${res.status}`);
    }
    return { blob: await res.blob(), lang: res.headers.get("x-speech-lang") || lang };
  }

  // Wait for the end of one piece. `el` is the element playing it.
  function playUntilEnd(el, my) {
    return new Promise((resolve, reject) => {
      const done = () => { cleanup(); resolve(); };
      const fail = () => { cleanup(); reject(new Error("Could not play the audio")); };
      const poll = setInterval(() => { if (my !== job) done(); }, 200);
      function cleanup() { clearInterval(poll); el.removeEventListener("ended", done); el.removeEventListener("error", fail); }
      el.addEventListener("ended", done);
      el.addEventListener("error", fail);
      el.play().catch(fail);
    });
  }

  // A message is told apart by its place (the group chat or Sprint it is in) and its id: two places can use the same id.
  const rowKey = (row) => (row ? `${row.dataset.scope || ""}|${row.dataset.id}` : "");

  function paint() {
    document.querySelectorAll('.actions [data-act="speak"]').forEach((btn) => {
      const on = activeId != null && rowKey(btn.closest(".msg-row, .vx-m")) === String(activeId);
      btn.classList.toggle("loading", on && state === "loading");
      btn.classList.toggle("playing", on && state === "playing");
      const label = on && state ? "Stop reading" : "Read aloud";
      btn.title = label; btn.setAttribute("aria-label", label);
    });
    // Other places that read a text aloud (the Huddle answer card): a button marked data-speak-id.
    document.querySelectorAll("[data-speak-id]").forEach((btn) => {
      const on = activeId != null && btn.dataset.speakId === String(activeId);
      btn.classList.toggle("loading", on && state === "loading");
      btn.classList.toggle("playing", on && state === "playing");
      const label = on && state ? "Stop reading" : "Listen";
      btn.setAttribute("aria-label", label);
      const t = btn.querySelector(".hd-listen-t");
      if (t) t.textContent = label;
    });
  }

  function stop() {
    job++;
    activeId = null; state = "";
    if (fetching) { fetching.abort(); fetching = null; }
    players.forEach((p) => p.pause());
    paint();
  }

  async function start(row) { return play(rowKey(row), replyText(row)); }

  async function play(id, text) {
    if (!text) return;
    stop();
    const my = ++job;
    activeId = id; state = "loading"; paint();
    players.forEach((p) => { p.src = SILENT; p.play().catch(() => {}); }); // unlock audio inside the click
    const list = chunks(text);
    const ctl = (fetching = new AbortController());
    const reqs = [];
    let lang = null;
    // Ask for piece i (in order, so the server renders them in order).
    const ask = (i) => {
      if (i >= list.length || reqs[i]) return;
      reqs[i] = fetchChunk(list[i], lang, ctl.signal);
      reqs[i].catch(() => {});
    };
    const urls = [];
    // Piece i, loaded into its player and ready to start. Called early for the next piece, while this one plays.
    const loaded = [];
    const load = (i) => (loaded[i] ||= (async () => {
      const got = await reqs[i];
      lang = got.lang || lang;
      const el = players[i % 2], url = URL.createObjectURL(got.blob);
      urls.push(url);
      el.src = url;
      el.load();
      return el;
    })());
    try {
      ask(0);
      for (let i = 0; i < list.length; i++) {
        const el = await load(i);
        if (my !== job) return;
        // Keep the next pieces rendering, and loaded in the idle player, while this one plays.
        for (let k = 1; k <= LOOKAHEAD; k++) ask(i + k);
        if (i + 1 < list.length) load(i + 1).catch(() => {});
        state = "playing"; paint();
        await playUntilEnd(el, my);
        if (my !== job) return;
      }
      stop();
    } catch (err) {
      if (my !== job) return;
      stop();
      MB.toast(`Couldn't read this aloud. ${err.message}`, { kind: "error" });
    } finally {
      urls.forEach((u) => URL.revokeObjectURL(u));
    }
  }

  document.addEventListener("click", (e) => {
    const btn = e.target.closest('.actions [data-act="speak"]');
    if (!btn) return;
    e.preventDefault(); e.stopPropagation();
    const row = btn.closest(".msg-row, .vx-m");
    if (activeId != null && row && rowKey(row) === String(activeId)) return void stop();
    if (row) start(row);
  }, true);

  // Other features ask for speech by id and text: MB.speech.toggle("huddle-3", "The answer"). Click again to stop.
  MB.speech = { stop, toggle: (id, text) => (activeId != null && String(id) === String(activeId) ? stop() : play(String(id), text)), paint };

  // The chat re-renders often; keep the playing state on the right button.
  const msgs = document.getElementById("messages");
  if (msgs) new MutationObserver(() => { if (activeId != null) paint(); }).observe(msgs, { childList: true, subtree: true });

  // Stop when switching chats.
  window.addEventListener("hashchange", stop);

  fetch("/api/speech").then((r) => (r.ok ? r.json() : null)).then((d) => {
    if (d && d.ready) document.body.classList.add("mb-speech");
  }).catch(() => {});
})();
