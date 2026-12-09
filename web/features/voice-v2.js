// Thin browser client for direct duplex voice v2 over same-site WebSocket.
(function () {
  "use strict";
  const T = (s, ...a) => (window.MB?.t ? MB.t(s, ...a) : s);
  const esc = (s) => (window.MB?.esc ? MB.esc(s) : String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c])));
  const MIC_KEY = "mb_voice_mic";
  const PTT_KEY = "mb_voice_ptt";
  const savedMic = () => { try { return localStorage.getItem(MIC_KEY) || ""; } catch { return ""; } };
  const savedPtt = () => { try { return localStorage.getItem(PTT_KEY) === "1"; } catch { return false; } };
  const ICON = {
    back: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M15 18l-6-6 6-6"/></svg>',
    mic: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="2" width="6" height="11" rx="3"/><path d="M5 10a7 7 0 0 0 14 0M12 19v3"/></svg>',
    micOff: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 5a3 3 0 0 1 6 0v5a3 3 0 0 1-.4 1.5"/><path d="M19 10a7 7 0 0 1-11.4 5.4M5 10a7 7 0 0 0 2.5 5.3M12 19v3M3 3l18 18"/></svg>',
    ptt: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 11V6a2 2 0 0 0-4 0v4M14 10V4a2 2 0 0 0-4 0v6M10 10.5V6a2 2 0 0 0-4 0v8l-1.3-1.3a2 2 0 0 0-2.8 2.8L7 21h9a4 4 0 0 0 4-4v-6a2 2 0 0 0-2-2z"/></svg>',
    stop: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="6" y="6" width="12" height="12" rx="2"/></svg>',
    hang: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.79 19.79 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6A19.79 19.79 0 0 1 2.12 4.18 2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72c.13.96.36 1.9.7 2.81a2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45c.91.34 1.85.57 2.81.7A2 2 0 0 1 22 16.92z"/></svg>',
    cc: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="5" width="20" height="14" rx="2.5"/><path d="M10 10a2.5 2.5 0 1 0 0 4M17 10a2.5 2.5 0 1 0 0 4"/></svg>',
    ccOff: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M2 8v8.5A2.5 2.5 0 0 0 4.5 19H17M22 15.5V7.5A2.5 2.5 0 0 0 19.5 5H7M3 3l18 18"/></svg>',
    x: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M18 6L6 18M6 6l12 12"/></svg>',
  };

  const FACE_STATE = {
    Connecting: "listening",
    Ready: "listening",
    Listening: "listening",
    Muted: "asleep",
    "Hold mic to talk": "idle",
    Thinking: "thinking",
    Working: "working",
    Speaking: "idle",
    Interrupted: "listening",
    Stopped: "idle",
    "On hold": "asleep",
    Ended: "idle",
  };
  const UI_STATE = {
    Connecting: "connecting",
    Ready: "listening",
    Listening: "listening",
    Muted: "muted",
    "Hold mic to talk": "idle",
    Thinking: "thinking",
    Working: "working",
    Speaking: "speaking",
    Interrupted: "listening",
    Stopped: "listening",
    "On hold": "muted",
    Ended: "over",
  };

  let cur = null, dock = null, tray = null;
  const lsGet = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
  const lsSet = (k, v) => { try { localStorage.setItem(k, v); } catch { /* not remembered */ } };
  function active() { return !!(cur && !cur.closed); }
  function blurFocusedInput() { const ae = document.activeElement; if (ae && typeof ae.blur === "function") ae.blur(); }
  function faceHtml(bot, size, state) {
    if (window.MB?.faceHtml) return MB.faceHtml(bot, size, state, { fixed: true, dot: false, big: true });
    if (window.MB?.avatarP) return MB.avatarP(bot, size, { state, dot: false });
    return esc((bot.name || "B").slice(0, 1).toUpperCase());
  }
  function fmtClock(since) {
    const s = Math.max(0, Math.floor((Date.now() - (since || Date.now())) / 1000));
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  }
  function tellShell(st) {
    try {
      if (typeof window.MB?.setCall === "function") {
        MB.setCall(st && !st.closed ? { botId: st.bot.id, name: st.bot.name, since: st.since, muted: !!st.muted } : null);
      }
    } catch { /* shell not present */ }
  }

  function buildScreen(bot, ptt, st) {
    blurFocusedInput();
    const el = document.createElement("div");
    el.className = "vc vc-v2";
    el.dataset.state = st?.uiState || "connecting";
    el.style.setProperty("--c", bot.color || "var(--text-2)");
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-label", T("Call with {0}", bot.name));
    const face = st?.faceState || "listening";
    const fHtml = faceHtml(bot, 128, face);
    const muted = !!st?.muted;
    const label = st?.statusLabel || "Connecting";
    const temper = (window.MB?.temperOf ? MB.temperOf(bot) : null) || bot.temper || "steady";
    el.innerHTML = `
      <header class="vc-top">
        <button type="button" class="icon-btn vc-back" data-vc="min" title="${esc(T("Back to chat"))}" aria-label="${esc(T("Back to chat"))}">${ICON.back}</button>
        <span class="vc-meta"><span class="vc-live"><i></i><span>${esc(T(st?.mode === "local" ? "Local voice" : "Duplex call"))}</span></span><span class="vc-time" data-vc="time">${fmtClock(st?.since)}</span></span>
        <span class="vc-tr"><select class="mb-input" data-vc="mic" aria-label="${esc(T("Microphone"))}" hidden></select><select class="mb-input" data-vc="voice" aria-label="${esc(T("Voice"))}" hidden></select></span>
      </header>
      <div class="vc-stage">
        <div class="vc-id">
          <div class="vc-ring" data-vc="ring" data-temper="${esc(temper)}"><div class="vc-dots" aria-hidden="true">${Array.from({ length: 14 }, (_, i) => `<span style="--i:${i}"></span>`).join("")}</div><div class="vc-face" data-vc="face">${fHtml}</div></div>
          <h2 class="vc-name">${esc(bot.name)}</h2>
          <p class="vc-state" data-vc="state" aria-live="polite">${esc(T(label))}</p>
          <button type="button" class="vc-need" data-vc="need" ${st?.needText ? "" : "hidden"}>${esc(st?.needText || "")}</button>
        </div>
        <div class="vc-cap" data-vc="cap" role="log" aria-label="${esc(T("What is being said"))}" aria-live="off" tabindex="0"></div>
      </div>
      <button type="button" class="vc-hold" data-vc="hold"${ptt ? "" : " hidden"}>${ICON.mic}<span>${esc(T("Hold to talk"))}</span></button>
      <footer class="vc-bar">
        <button type="button" class="vc-btn${muted ? " on" : ""}" data-vc="mute" aria-pressed="${muted}"><span class="vc-ico">${muted ? ICON.micOff : ICON.mic}</span><span class="vc-lab">${esc(T(muted ? "Unmute" : "Mute"))}</span></button>
        <button type="button" class="vc-btn${ptt ? " on" : ""}" data-vc="ptt" aria-pressed="${ptt}"><span class="vc-ico">${ICON.ptt}</span><span class="vc-lab">${esc(T("Push to talk"))}</span></button>
        <button type="button" class="vc-btn" data-vc="stop"><span class="vc-ico">${ICON.stop}</span><span class="vc-lab">${esc(T("Stop"))}</span></button>
        <button type="button" class="vc-btn end" data-vc="hang"><span class="vc-ico">${ICON.hang}</span><span class="vc-lab">${esc(T("Hang up"))}</span></button>
      </footer>`;
    el.style.setProperty("--g", (st?.lvl || 0).toFixed(2));
    const ring = el.querySelector('[data-vc="ring"]');
    if (ring) {
      ring.style.setProperty("--c", bot.color || "var(--text-2)");
      ring.style.setProperty("--lvl", (st?.lvl || 0).toFixed(2));
      ring.classList.toggle("talk", label === "Speaking");
    }
    if (st) st.lastFace = face;
    document.body.appendChild(el);
    document.documentElement.classList.add("vc-lock");
    el.querySelector('[data-vc="hang"]')?.focus({ preventScroll: true });
    return el;
  }

  function setStatus(st, label) {
    if (!st) return;
    const shown = st.muted && (label === "Listening" || label === "Ready") ? "Muted" : label;
    st.statusLabel = shown;
    st.uiState = UI_STATE[shown] || "listening";
    st.faceState = FACE_STATE[shown] || "idle";
    if (st.el) {
      st.el.dataset.state = st.uiState;
      const node = st.el.querySelector('[data-vc="state"]');
      if (node) node.textContent = T(shown);
      const ring = st.el.querySelector('[data-vc="ring"]');
      if (ring) ring.classList.toggle("talk", shown === "Speaking");
      if (st.lastFace !== st.faceState) {
        st.lastFace = st.faceState;
        const fEl = st.el.querySelector('[data-vc="face"]');
        if (fEl) fEl.innerHTML = faceHtml(st.bot, 128, st.faceState);
      }
    }
    paintDock(st);
    tellShell(st);
  }

  function renderCaptionNode(st, item) {
    const who = item.role === "user" ? T("You:") : (st?.bot?.name || "Bot");
    const p = document.createElement("p");
    p.className = "t " + (item.role === "user" ? "you" : "bot");
    const b = document.createElement("b");
    b.textContent = who;
    const span = document.createElement("span");
    span.textContent = item.text;
    p.append(b, span);
    return p;
  }

  function addCaption(st, role, text) {
    if (!st || !text) return;
    const item = { role, text };
    st.captions = st.captions || [];
    st.captions.push(item);
    if (st.captions.length > 80) st.captions.shift();
    const cap = st.el?.querySelector('[data-vc="cap"]');
    if (cap) {
      cap.appendChild(renderCaptionNode(st, item));
      cap.scrollTop = cap.scrollHeight;
    }
    paintTray(st);
  }
  function showCardNeed(st, msg) {
    if (!st) return;
    st.needText = msg || T("Open chat card");
    const b = st.el?.querySelector('[data-vc="need"]');
    if (b) { b.hidden = false; b.textContent = st.needText; }
  }

  function showTray(st) {
    hideTray();
    if (!st || st.closed || st.trayOff) return;
    const el = document.createElement("div");
    el.className = "vc-tray"; el.setAttribute("role", "region"); el.setAttribute("aria-label", T("Captions"));
    el.innerHTML = `<button type="button" class="vc-tray-tab" data-t="tab" aria-label="${esc(T("Captions"))}" aria-expanded="false">${ICON.cc}<span>${esc(T("Captions"))}</span></button>
      <section class="vc-tray-card"><header><b>${esc(T("Captions"))}</b><span class="vc-tray-acts"><button type="button" class="icon-btn" data-t="off" aria-label="${esc(T("Turn captions off"))}">${ICON.ccOff}</button><button type="button" class="icon-btn" data-t="x" aria-label="${esc(T("Close"))}">${ICON.x}</button></span></header><div class="vc-tray-log" data-t="log" role="log" tabindex="0"></div></section>`;
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-t]");
      if (!b || !tray) return;
      if (tray.dragged) { tray.dragged = false; return; }
      if (b.dataset.t === "off") { st.trayOff = true; hideTray(); return; }
      tray.open = b.dataset.t === "tab";
      lsSet("vbTray", tray.open ? "1" : "0");
      tray.stick = true;
      paintTray(st);
    });
    document.body.appendChild(el);
    tray = { el, st, open: lsGet("vbTray") === "1", stick: true, dragged: false };
    paintTray(st);
  }
  function hideTray() { if (tray) { tray.el.remove(); tray = null; } }
  function paintTray(st) {
    if (!tray || tray.st !== st) return;
    if (st.closed) { hideTray(); return; }
    tray.el.classList.toggle("open", tray.open);
    tray.el.querySelector('[data-t="tab"]')?.setAttribute("aria-expanded", String(tray.open));
    if (!tray.open) return;
    const log = tray.el.querySelector('[data-t="log"]');
    if (!log) return;
    log.innerHTML = "";
    const items = (st.captions || []).slice(-12);
    if (!items.length) {
      const p = document.createElement("p");
      p.className = "t none";
      const sp = document.createElement("span");
      sp.textContent = T("Words show here as you talk.");
      p.appendChild(sp);
      log.appendChild(p);
    } else {
      items.forEach((it) => log.appendChild(renderCaptionNode(st, it)));
    }
    if (tray.stick) log.scrollTop = log.scrollHeight;
  }

  function showDock(st) {
    hideDock();
    if (!st || st.closed || typeof window.MB?.setCall === "function") return;
    const d = document.createElement("div");
    d.className = "vc-dock"; d.setAttribute("role", "group"); d.setAttribute("aria-label", T("Call with {0}", st.bot.name));
    d.innerHTML = `<button type="button" class="vc-dock-open" data-d="open" aria-label="${esc(T("Call with {0}", st.bot.name))}"><span class="vc-dock-face" data-d="face"></span><span class="vc-dock-t"><b>${esc(st.bot.name)}</b><i data-d="line">${esc(T("Listening"))}</i></span><span class="vc-dock-lvl" aria-hidden="true"><u></u><u></u><u></u><u></u></span></button>
      <button type="button" class="vc-dock-b" data-d="mute" aria-label="${esc(T("Mute"))}" aria-pressed="false">${ICON.mic}</button>
      <button type="button" class="vc-dock-b end" data-d="hang" aria-label="${esc(T("Hang up"))}">${ICON.hang}</button>`;
    d.addEventListener("click", (e) => {
      const b = e.target.closest("[data-d]");
      if (!b) return;
      if (b.dataset.d === "open") reopen();
      else if (b.dataset.d === "mute") setMuted(st, !st.muted);
      else if (b.dataset.d === "hang") stop();
    });
    document.body.appendChild(d);
    dock = { el: d, st, face: "" };
    paintDock(st);
  }
  function hideDock() { if (dock) { dock.el.remove(); dock = null; } }
  function paintDock(st) {
    if (!dock || dock.st !== st) return;
    if (st.closed) { hideDock(); return; }
    const q = (k) => dock.el.querySelector(`[data-d="${k}"]`);
    dock.el.dataset.state = st.uiState || "listening";
    dock.el.style.setProperty("--c", st.bot.color || "var(--text-2)");
    dock.el.style.setProperty("--lvl", (st.lvl || 0).toFixed(2));
    const line = q("line");
    if (line) line.textContent = `${T(st.muted ? "Muted" : (st.statusLabel || "Listening"))} · ${fmtClock(st.since)}`;
    const face = st.faceState || "listening";
    if (dock.face !== face) {
      dock.face = face;
      const fNode = q("face");
      if (fNode) fNode.innerHTML = faceHtml(st.bot, 40, face);
    }
    const m = q("mute");
    if (m) {
      m.classList.toggle("on", !!st.muted);
      m.setAttribute("aria-pressed", String(!!st.muted));
      m.setAttribute("aria-label", T(st.muted ? "Unmute" : "Mute"));
      m.innerHTML = st.muted ? ICON.micOff : ICON.mic;
    }
  }

  function minimise(st = cur) {
    if (!st || st.closed || !st.el) return;
    const oldEl = st.el;
    st.el = null;
    st.minimized = true;
    st.cleanupPtt?.();
    st.cleanupPtt = null;
    oldEl.classList.add("out");
    setTimeout(() => oldEl.remove(), 200);
    document.documentElement.classList.remove("vc-lock");
    showDock(st);
    showTray(st);
    tellShell(st);
  }

  function reopen() {
    if (!cur || cur.closed || cur.el) return;
    const st = cur;
    st.minimized = false;
    hideDock();
    hideTray();
    st.el = buildScreen(st.bot, st.pttMode, st);
    const cap = st.el.querySelector('[data-vc="cap"]');
    if (cap && st.captions?.length) {
      st.captions.forEach((item) => cap.appendChild(renderCaptionNode(st, item)));
      cap.scrollTop = cap.scrollHeight;
    }
    wireControls(st);
    void loadVoicePicker(st);
    void loadMicPicker(st);
    setStatus(st, st.statusLabel || "Listening");
  }

  function setMuted(st, on) {
    if (!st || st.closed) return;
    st.muted = !!on;
    if (st.muted) {
      stopLocalSpeech(st);
      stopLocalRec(st);
      if (st.pttHeld) pttUp(st);
      if (st.speaking) {
        st.speaking = false;
        st.voicedFrames = 0;
        st.chunkFrames = 0;
        st.silentFrames = 0;
        st.preRoll = [];
        if (st.ws?.readyState === 1) st.ws.send(JSON.stringify({ type: "clear_pcm" }));
      }
    } else if (st.mode === "local" && !st.pttMode) {
      startLocalRec(st);
    }
    const btn = st.el?.querySelector('[data-vc="mute"]');
    if (btn) {
      btn.setAttribute("aria-pressed", String(st.muted));
      btn.classList.toggle("on", st.muted);
      const ico = btn.querySelector(".vc-ico");
      if (ico) ico.innerHTML = st.muted ? ICON.micOff : ICON.mic;
      const lab = btn.querySelector(".vc-lab");
      if (lab) lab.textContent = T(st.muted ? "Unmute" : "Mute");
    }
    setStatus(st, st.muted ? "Muted" : (st.sources.length || st.localSpeaking) ? "Speaking" : st.pttMode ? "Hold mic to talk" : "Listening");
  }

  function startLevelLoop(st) {
    if (st.raf) cancelAnimationFrame(st.raf);
    let sampleBuf = null;
    const sampleAnalyser = (an) => {
      if (!an) return 0;
      if (!sampleBuf || sampleBuf.length !== an.fftSize) sampleBuf = new Uint8Array(an.fftSize);
      an.getByteTimeDomainData(sampleBuf);
      let sum = 0;
      for (let i = 0; i < sampleBuf.length; i++) {
        const v = (sampleBuf[i] - 128) / 128;
        sum += v * v;
      }
      return Math.min(1, Math.sqrt(sum / sampleBuf.length) * 3.8);
    };
    const tick = () => {
      if (!st || st.closed || cur !== st) return;
      let raw = 0;
      if (!st.pausedPlayback && (st.sources.length || st.localSpeaking)) {
        raw = st.sources.length && st.outAnalyser
          ? sampleAnalyser(st.outAnalyser)
          : (0.22 + 0.24 * Math.abs(Math.sin(performance.now() / 130)));
      } else if (!st.muted && st.inAnalyser && (!st.pttMode || st.pttHeld)) {
        raw = sampleAnalyser(st.inAnalyser);
      }
      const next = st.lvl * 0.68 + raw * 0.32;
      st.lvl = next < 0.012 && raw < 0.012 ? 0 : next;
      st.el?.style.setProperty("--g", st.lvl.toFixed(2));
      const ring = st.el?.querySelector('[data-vc="ring"]');
      if (ring) ring.style.setProperty("--lvl", st.lvl.toFixed(2));
      if (dock?.st === st) dock.el.style.setProperty("--lvl", st.lvl.toFixed(2));
      window.MB?.emitCallLevel?.(st.lvl);
      st.raf = requestAnimationFrame(tick);
    };
    st.raf = requestAnimationFrame(tick);
  }

  function clearResumeTimer(st) { if (st?.resumeTimer) { clearTimeout(st.resumeTimer); st.resumeTimer = null; } }
  function pausePlayback(st) {
    if (!st || st.closed || st.pausedPlayback || !st.sources.length) return;
    st.pausedPlayback = true; clearResumeTimer(st); void st.outCtx?.suspend?.().catch(() => {}); setStatus(st, "Listening");
  }
  function resumePlayback(st) {
    clearResumeTimer(st);
    if (!st || st.closed || !st.pausedPlayback) return;
    st.pausedPlayback = false; void st.outCtx?.resume?.().catch(() => {}); setStatus(st, st.sources.length ? "Speaking" : "Listening");
  }
  function stopLocalSpeech(st) {
    if (!st) return;
    st.localQueue = [];
    st.localSpeaking = false;
    try { window.speechSynthesis?.cancel?.(); } catch { /* ignore */ }
  }

  function speakLocal(st, msg) {
    if (!st || st.closed || (msg.gen && msg.gen < st.dropBelowGen)) return;
    const text = String(msg.text || "").trim();
    if (!text) return;
    const ss = window.speechSynthesis;
    const Utter = window.SpeechSynthesisUtterance;
    if (!ss || !Utter) return;
    const pump = () => {
      if (!st || st.closed || !st.localQueue.length) {
        if (st) {
          st.localSpeaking = false;
          if (!st.closed && !st.sources.length && !st.pausedPlayback) {
            setStatus(st, st.muted ? "Muted" : st.pttMode ? "Hold mic to talk" : "Listening");
          }
        }
        return;
      }
      const item = st.localQueue.shift();
      if (item.gen && item.gen < st.dropBelowGen) { pump(); return; }
      const u = new Utter(item.text);
      const want = String(item.lang || "en").slice(0, 2).toLowerCase();
      const voices = ss.getVoices ? ss.getVoices() : [];
      const match = voices.find((v) => String(v.lang || "").toLowerCase().startsWith(want));
      if (match) u.voice = match;
      u.lang = want === "es" ? "es-MX" : "en-US";
      u.rate = Math.max(0.75, Math.min(1.4, Number(item.speed || st.sess?.speed || 1)));
      u.onstart = () => {
        if (!st || st.closed) return;
        st.localSpeaking = true;
        if (!st.pausedPlayback) setStatus(st, "Speaking");
      };
      u.onend = () => { if (cur === st && !st.closed) pump(); };
      u.onerror = () => { if (cur === st && !st.closed) pump(); };
      st.localSpeaking = true;
      if (!st.pausedPlayback) setStatus(st, "Speaking");
      try { ss.speak(u); } catch { st.localSpeaking = false; }
    };
    st.localQueue.push({ text, lang: msg.lang, speed: msg.speed, gen: msg.gen });
    if (!st.localSpeaking && !ss.speaking) pump();
  }

  function stopLocalRec(st) {
    if (!st) return;
    if (st.localRecRestart) { clearTimeout(st.localRecRestart); st.localRecRestart = null; }
    const rec = st.localRec;
    st.localRec = null;
    if (rec) {
      try { rec.onend = null; rec.onerror = null; rec.onresult = null; rec.onspeechstart = null; rec.stop?.(); } catch { /* ignore */ }
    }
  }

  function startLocalRec(st) {
    if (!st || st.closed || st.muted || st.mode !== "local" || cur !== st || st.localRec) return;
    const Rec = window.SpeechRecognition || window.webkitSpeechRecognition;
    if (!Rec) return;
    const rec = new Rec();
    const lang = /^es/i.test(document.documentElement.lang || "") ? "es-MX" : "en-US";
    rec.continuous = true;
    rec.interimResults = true;
    rec.lang = lang;
    rec.onspeechstart = () => {
      if (!st || st.closed || st.muted) return;
      if (st.localSpeaking || st.sources.length) { stopLocalSpeech(st); sendBargeIn(); }
    };
    rec.onresult = (ev) => {
      if (!st || st.closed || st.muted || st.ws?.readyState !== 1) return;
      let finalTxt = "";
      let hasInterim = false;
      for (let i = ev.resultIndex || 0; i < ev.results.length; i++) {
        const r = ev.results[i];
        if (r.isFinal) finalTxt += String(r[0]?.transcript || "") + " ";
        else if (String(r[0]?.transcript || "").trim()) hasInterim = true;
      }
      if (hasInterim && (st.localSpeaking || st.sources.length)) { stopLocalSpeech(st); sendBargeIn(); }
      const clean = finalTxt.trim();
      if (clean) {
        if (st.localSpeaking || st.sources.length) { stopLocalSpeech(st); sendBargeIn(); }
        st.ws.send(JSON.stringify({ type: "local_utterance", text: clean, lang }));
        setStatus(st, "Thinking");
      }
    };
    rec.onerror = () => { /* handled in onend */ };
    rec.onend = () => {
      st.localRec = null;
      if (!st.closed && !st.muted && !st.pttMode && st.mode === "local" && cur === st) {
        st.localRecRestart = setTimeout(() => { st.localRecRestart = null; startLocalRec(st); }, 250);
      }
    };
    st.localRec = rec;
    try { rec.start(); } catch { st.localRec = null; }
  }

  function stopAudio(st) {
    if (!st) return;
    clearResumeTimer(st); st.pausedPlayback = false;
    stopLocalSpeech(st);
    st.sources.forEach((src) => { try { src.stop(); src.disconnect(); } catch { /* ended */ } });
    st.sources = []; st.nextPlayAt = 0;
    if (!st.closed) void st.outCtx?.resume?.().catch(() => {});
  }

  function playPcm24k(st, buf) {
    if (!st?.outCtx || st.closed || !(buf instanceof ArrayBuffer) || buf.byteLength < 2) return;
    if (st.chunkGen < st.dropBelowGen) return;
    const int16 = new Int16Array(buf);
    const ab = st.outCtx.createBuffer(1, int16.length, 24000);
    const ch = ab.getChannelData(0);
    for (let i = 0; i < int16.length; i++) ch[i] = int16[i] / 32768;
    const src = st.outCtx.createBufferSource();
    src.buffer = ab;
    if (st.outCtx.state === "suspended") void st.outCtx.resume?.().catch(() => {});
    src.connect(st.outAnalyser || st.outCtx.destination);
    const now = st.outCtx.currentTime;
    const at = Math.max(now + 0.005, st.nextPlayAt || now + 0.005);
    st.nextPlayAt = at + ab.duration;
    st.sources.push(src);
    src.onended = () => {
      st.sources = st.sources.filter((x) => x !== src);
      if (!st.sources.length && !st.closed && !st.pausedPlayback) {
        if (st.briefingActive) { st.briefingActive = false; emitBriefingState(false); }
        if (st.onIdle) st.onIdle();
        else setStatus(st, st.muted ? "Muted" : st.pttMode ? "Hold mic to talk" : "Listening");
      }
    };
    if (!st.pausedPlayback) setStatus(st, "Speaking");
    src.start(at);
  }

  function downsample16k(floatBuf, inRate) {
    const ratio = inRate / 16000;
    const outLen = Math.floor(floatBuf.length / ratio);
    const out = new Int16Array(outLen);
    for (let i = 0; i < outLen; i++) {
      const sample = Math.max(-1, Math.min(1, floatBuf[Math.floor(i * ratio)] || 0));
      out[i] = sample < 0 ? sample * 0x8000 : sample * 0x7fff;
    }
    return out.buffer;
  }

  async function attachMic(st) {
    if (!navigator.mediaDevices?.getUserMedia || st.closed || cur !== st) return;
    try {
      try { st.inAnalyser?.disconnect(); st.proc?.disconnect(); st.inCtx?.close(); } catch { /* closing */ }
      st.stream?.getTracks().forEach((t) => t.stop());
      st.inAnalyser = null; st.proc = null; st.inCtx = null; st.stream = null;
      const micId = savedMic();
      const base = { echoCancellation: true, noiseSuppression: true, autoGainControl: true };
      try {
        st.stream = await navigator.mediaDevices.getUserMedia({ audio: micId ? { ...base, deviceId: { exact: micId } } : base });
      } catch {
        st.stream = await navigator.mediaDevices.getUserMedia({ audio: base });
      }
      if (st.closed || cur !== st) {
        st.stream?.getTracks().forEach((t) => t.stop());
        st.stream = null;
        return;
      }
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return;
      st.inCtx = new Ctx();
      if (st.inCtx.state === "suspended") void st.inCtx.resume?.().catch(() => {});
      const src = st.inCtx.createMediaStreamSource(st.stream);
      const analyser = st.inCtx.createAnalyser();
      analyser.fftSize = 256;
      const proc = st.inCtx.createScriptProcessor(2048, 1, 1);
      proc.onaudioprocess = (e) => onMicAudio(st, e.inputBuffer.getChannelData(0), st.inCtx.sampleRate);
      const z = st.inCtx.createGain();
      z.gain.value = 0;
      src.connect(analyser);
      analyser.connect(proc);
      proc.connect(z);
      z.connect(st.inCtx.destination);
      st.inAnalyser = analyser;
      st.proc = proc;
      void loadMicPicker(st);
    } catch { /* Mic unavailable in headless or denied environment; WS still works */ }
  }

  async function loadMicPicker(st) {
    const sel = st?.el?.querySelector('[data-vc="mic"]');
    if (!sel || !navigator.mediaDevices?.enumerateDevices) return;
    try {
      const devs = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === "audioinput");
      if (!devs.length) return;
      const track = st.stream?.getAudioTracks?.()[0];
      const activeId = track?.getSettings?.().deviceId || savedMic();
      sel.innerHTML = devs.map((d, i) => `<option value="${esc(d.deviceId)}"${d.deviceId === activeId ? " selected" : ""}>${esc(d.label || T("Microphone {0}", i + 1))}</option>`).join("");
      sel.title = track?.label || T("Microphone");
      sel.hidden = false;
      sel.onchange = async () => {
        try { localStorage.setItem(MIC_KEY, sel.value); } catch { /* ignore */ }
        await attachMic(st);
        MB.toast?.(T("Saved."));
      };
    } catch { /* fallback quietly */ }
  }

  function onMicAudio(st, samples, rate) {
    if (!st || st.closed || st.muted || st.ws?.readyState !== 1) return;
    if (st.mode === "local") return;
    const frame = downsample16k(samples, rate);
    if (st.pttMode) {
      if (!st.pttHeld) return;
      st.voicedFrames++; st.chunkFrames++; st.ws.send(frame);
      if (st.chunkFrames >= 160) { st.chunkFrames = 0; st.ws.send(JSON.stringify({ type: "stt_chunk" })); }
      return;
    }
    let sum = 0;
    for (let i = 0; i < samples.length; i++) sum += samples[i] * samples[i];
    const rms = Math.sqrt(sum / samples.length), now = performance.now();
    const hasOut = st.sources.length > 0, botTalking = hasOut && !st.pausedPlayback;
    const thresh = hasOut ? 0.036 : (st.speaking ? 0.016 : 0.018);
    if (rms > thresh) {
      clearResumeTimer(st);
      if (!st.speaking) {
        st.speaking = true; st.voicedFrames = 0; st.chunkFrames = 0;
        st.ws.send(JSON.stringify({ type: "speech_start" }));
        st.preRoll.forEach((f) => st.ws.send(f)); st.preRoll = [];
      }
      st.voicedFrames++; st.chunkFrames++; st.silentFrames = 0; st.lastVoiceAt = now; st.ws.send(frame);
      const chunkDue = st.pausedPlayback ? st.chunkFrames >= 120 : ((st.chunkFrames >= 150 && rms < 0.028) || st.chunkFrames >= 180);
      if (chunkDue) { st.chunkFrames = 0; st.ws.send(JSON.stringify({ type: "stt_chunk" })); }
      if (botTalking && st.voicedFrames >= 3) pausePlayback(st);
    } else if (st.speaking) {
      st.silentFrames++;
      if (st.silentFrames <= 3) st.ws.send(frame);
      if (!st.pausedPlayback && st.silentFrames === 4 && st.chunkFrames >= 55) { st.chunkFrames = 0; st.ws.send(JSON.stringify({ type: "stt_chunk" })); }
      const silenceMs = st.pausedPlayback ? 360 : (st.voicedFrames >= 20 ? 680 : 480);
      if (now - st.lastVoiceAt > silenceMs) finishHandsFreeTurn(st, hasOut);
    } else {
      st.preRoll.push(frame);
      if (st.preRoll.length > 2) st.preRoll.shift();
    }
  }

  function finishHandsFreeTurn(st, hasOut) {
    const frames = st.voicedFrames;
    st.speaking = false; st.voicedFrames = 0; st.chunkFrames = 0; st.silentFrames = 0;
    if (frames >= (hasOut ? 3 : 2)) {
      st.ws.send(JSON.stringify({ type: "end_utterance" }));
      setStatus(st, "Thinking");
      if (st.pausedPlayback) { clearResumeTimer(st); st.resumeTimer = setTimeout(() => resumePlayback(st), 2200); }
    } else {
      st.ws.send(JSON.stringify({ type: "clear_pcm" }));
      if (st.pausedPlayback) resumePlayback(st);
    }
  }

  function handleJson(st, msg) {
    st.events.push(msg);
    if (st.events.length > 100) st.events.shift();
    if (msg.type === "ready") {
      if (msg.mode) st.mode = msg.mode;
      if (msg.localTts) st.localTts = msg.localTts;
      if (st.mode === "local" && !st.muted && !st.pttMode) startLocalRec(st);
      setStatus(st, "Listening");
      return;
    }
    if (msg.type === "tts_chunk") { st.chunkGen = msg.gen; return; }
    if (msg.type === "local_tts") { speakLocal(st, msg); return; }
    if (msg.type === "turn_started") { if (msg.gen) st.dropBelowGen = Math.max(st.dropBelowGen, msg.gen); setStatus(st, "Thinking"); return; }
    if (msg.type === "status") {
      const m = msg.state === "working" ? "Working" : msg.state === "thinking" ? "Thinking" : msg.state === "speaking" ? "Speaking" : "Listening";
      setStatus(st, m);
      return;
    }
    if (msg.type === "no_speech") { if (!st.speaking) { resumePlayback(st); setStatus(st, "Listening"); } return; }
    if (msg.type === "transcript") {
      if (msg.gen) st.dropBelowGen = Math.max(st.dropBelowGen, msg.gen);
      if (st.pausedPlayback || st.sources.length) stopAudio(st);
      addCaption(st, "user", msg.text);
    } else if (msg.type === "bot_text") addCaption(st, "bot", msg.text);
    else if (msg.type === "barge_in_ack") { if (msg.gen) st.dropBelowGen = Math.max(st.dropBelowGen, msg.gen); st.briefingActive = false; stopAudio(st); setStatus(st, "Interrupted"); emitBriefingState(false); }
    else if (msg.type === "briefing_started") { if (msg.gen) st.dropBelowGen = Math.max(st.dropBelowGen, msg.gen); st.briefingActive = true; stopAudio(st); addCaption(st, "bot", msg.script || T("Morning executive briefing prepared.")); setStatus(st, "Speaking"); emitBriefingState(true); }
    else if (msg.type === "stopped") { if (msg.gen) st.dropBelowGen = Math.max(st.dropBelowGen, msg.gen); st.briefingActive = false; stopAudio(st); setStatus(st, "Stopped"); emitBriefingState(false); }
    else if (msg.type === "approval_blocked") {
      addCaption(st, "bot", msg.message);
      showCardNeed(st, T("Approval needed in chat — tap the card there."));
      MB.toast?.(msg.message, { ms: 5000 });
    } else if (msg.type === "card_pending") showCardNeed(st, T("Open chat card"));
    else if (msg.type === "handoff") { minimise(st); MB.openBot?.(st.bot.id); }
    else if (msg.type === "limit_reached" || msg.type === "error") {
      if (st.pausedPlayback) resumePlayback(st);
      if (msg.type !== "limit_reached") setStatus(st, "Listening");
      MB.toast?.(msg.message || T("Voice call ended."), { kind: "error", ms: 5000 });
      if (msg.type === "limit_reached") stop();
    }
  }

  async function loadVoicePicker(st) {
    const sel = st?.el?.querySelector('[data-vc="voice"]');
    if (!sel) return;
    try {
      const info = await MB.api("GET", "/api/voice");
      const voices = info?.voices || [];
      if (!voices.length) return;
      const curVoice = info.botVoices?.[st.bot.id] || info.voice || voices[0].id;
      sel.innerHTML = voices.map((v) => `<option value="${esc(v.id)}"${v.id === curVoice ? " selected" : ""}>${esc(v.id)} · ${esc(v.feel)}</option>`).join("");
      sel.hidden = false;
      sel.onchange = () => {
        const v = sel.value;
        if (st.ws?.readyState === 1) st.ws.send(JSON.stringify({ type: "set_voice", voice: v }));
        void MB.api("PUT", "/api/voice/settings", { voice: v, botId: st.bot.id }).catch(() => {});
        MB.toast?.(T("Saved."));
      };
    } catch { /* fallback quietly */ }
  }

  function setHoldUi(st, down) {
    const b = st?.el?.querySelector('[data-vc="hold"]'), s = b?.querySelector("span");
    b?.classList.toggle("down", down);
    if (s) s.textContent = T(down ? "Release to send" : "Hold to talk");
  }
  function pttDown(st) {
    if (!st || st.closed || st.muted || !st.pttMode || st.pttHeld || st.ws?.readyState !== 1) return;
    st.pttHeld = true; st.voicedFrames = 0; st.chunkFrames = 0;
    if (st.sources.length || st.pausedPlayback || st.localSpeaking) sendBargeIn();
    if (st.mode === "local") {
      setHoldUi(st, true);
      startLocalRec(st);
      setStatus(st, "Listening");
      return;
    }
    st.ws.send(JSON.stringify({ type: "speech_start" }));
    setHoldUi(st, true); setStatus(st, "Listening");
  }
  function pttUp(st) {
    if (!st || !st.pttHeld) return;
    st.pttHeld = false; setHoldUi(st, false);
    if (st.mode === "local") {
      try { st.localRec?.stop?.(); } catch { /* ignore */ }
      return;
    }
    if (st.ws?.readyState === 1) {
      const sendTurn = st.voicedFrames >= 2;
      st.ws.send(JSON.stringify({ type: sendTurn ? "end_utterance" : "clear_pcm" }));
      if (sendTurn) setStatus(st, "Thinking");
    }
  }

  function setPttMode(st, on) {
    if (!st || st.closed) return;
    if (!on && st.pttHeld) pttUp(st);
    if (on && st.speaking) {
      st.speaking = false; st.voicedFrames = 0; st.chunkFrames = 0; st.silentFrames = 0;
      if (st.ws?.readyState === 1) st.ws.send(JSON.stringify({ type: "clear_pcm" }));
      if (st.pausedPlayback) resumePlayback(st);
    }
    st.pttMode = !!on;
    try { localStorage.setItem(PTT_KEY, st.pttMode ? "1" : "0"); } catch { /* ignore */ }
    const btn = st.el?.querySelector('[data-vc="ptt"]'), hold = st.el?.querySelector('[data-vc="hold"]');
    btn?.classList.toggle("on", st.pttMode);
    btn?.setAttribute("aria-pressed", String(st.pttMode));
    if (hold) hold.hidden = !st.pttMode;
  }

  function wireControls(st) {
    if (!st.el) return;
    st.el.addEventListener("click", (e) => {
      const btn = e.target.closest("[data-vc]");
      if (!btn) return;
      const k = btn.dataset.vc;
      if (k === "hang") stop();
      else if (k === "min") minimise(st);
      else if (k === "stop") sendStop();
      else if (k === "need") { minimise(st); MB.openBot?.(st.bot.id); }
      else if (k === "ptt") setPttMode(st, !st.pttMode);
      else if (k === "mute") setMuted(st, !st.muted);
    });
    st.el.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        minimise(st);
      }
    });
    const hold = st.el.querySelector('[data-vc="hold"]');
    if (hold) {
      hold.addEventListener("pointerdown", (e) => { e.preventDefault(); try { hold.setPointerCapture?.(e.pointerId); } catch {} pttDown(st); });
      ["pointerup", "pointercancel", "lostpointercapture"].forEach((ev) => hold.addEventListener(ev, () => pttUp(st)));
      hold.addEventListener("contextmenu", (e) => e.preventDefault());
    }
    const skip = (t) => ["INPUT", "TEXTAREA", "SELECT"].includes(t?.tagName || "");
    const onKd = (e) => { if (e.key === " " && st.pttMode && !skip(e.target)) { e.preventDefault(); if (!e.repeat) pttDown(st); } };
    const onKu = (e) => { if (e.key === " " && st.pttMode && !skip(e.target)) { e.preventDefault(); pttUp(st); } };
    const onBlur = () => pttUp(st);
    window.addEventListener("keydown", onKd); window.addEventListener("keyup", onKu); window.addEventListener("blur", onBlur);
    st.cleanupPtt = () => { window.removeEventListener("keydown", onKd); window.removeEventListener("keyup", onKu); window.removeEventListener("blur", onBlur); };
  }

  async function start(botId, opts) {
    if (active()) return;
    stopBriefing();
    const bot = MB.bot?.(botId);
    if (!bot) return;
    const reqMode = opts?.mode || "";
    const Ctx = window.AudioContext || window.webkitAudioContext, ptt = savedPtt();
    const outCtx = Ctx ? new Ctx() : null;
    if (outCtx?.state === "suspended") void outCtx.resume?.().catch(() => {});
    const outAnalyser = outCtx ? outCtx.createAnalyser() : null;
    if (outAnalyser) {
      outAnalyser.fftSize = 256;
      outAnalyser.connect(outCtx.destination);
    }
    let sess;
    try {
      sess = await MB.api("POST", "/api/voice/v2/session", { botId, mode: reqMode });
    } catch (e) {
      try { outAnalyser?.disconnect(); closeCtx(outCtx); } catch {}
      MB.toast?.(e.message || T("Could not start voice v2."), { kind: "error", ms: 5000 });
      return;
    }
    const st = {
      bot, sess, mode: sess.mode || reqMode || "v2", localTts: sess.localTts || "browser",
      localRec: null, localRecRestart: null, localQueue: [], localSpeaking: false,
      el: null, ws: null, closed: false, minimized: false, trayOff: false, muted: false, speaking: false,
      pausedPlayback: false, resumeTimer: null, dropBelowGen: 0, pttMode: ptt, pttHeld: false, cleanupPtt: null,
      voicedFrames: 0, chunkFrames: 0, silentFrames: 0, preRoll: [], lastVoiceAt: 0, outCtx, outAnalyser, inCtx: null, inAnalyser: null, stream: null, proc: null,
      sources: [], nextPlayAt: 0, chunkGen: 0, events: [], captions: [], needText: "", statusLabel: "Connecting", uiState: "connecting", faceState: "listening", lastFace: "",
      lvl: 0, raf: null, since: Date.now(), timer: null,
    };
    st.el = buildScreen(bot, ptt, st);
    cur = st;
    wireControls(st);
    startLevelLoop(st);
    tellShell(st);
    void loadVoicePicker(st);
    st.timer = setInterval(() => {
      const t = st.el?.querySelector('[data-vc="time"]');
      if (t) t.textContent = fmtClock(st.since);
      paintDock(st);
    }, 1000);
    const proto = location.protocol === "https:" ? "wss:" : "ws:";
    const ws = new WebSocket(`${proto}//${location.host}${sess.wsPath}`);
    ws.binaryType = "arraybuffer";
    st.ws = ws;
    ws.onopen = () => { void attachMic(st); };
    ws.onmessage = (ev) => {
      if (typeof ev.data === "string") { try { handleJson(st, JSON.parse(ev.data)); } catch { /* bad frame */ } }
      else if (ev.data instanceof ArrayBuffer) playPcm24k(st, ev.data);
    };
    ws.onclose = () => { if (cur === st && !st.closed) stop(); };
    return new Promise((res) => { const iv = setInterval(() => { if (!cur || st.closed || st.events.some((x) => x.type === "ready")) { clearInterval(iv); res(st); } }, 25); });
  }

  function decodeBase64Pcm(b64) {
    const bin = atob(b64 || ""), bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes.buffer;
  }

  let briefPlay = null, briefSeq = 0;
  function emitBriefingState(playing, extra) {
    document.dispatchEvent(new CustomEvent("mb-briefing-state", { detail: { playing, ...(extra || {}) } }));
  }
  function closeCtx(c) { try { if (c && c.state !== "closed") void c.close().catch(() => {}); } catch { /* closed */ } }
  function stopBriefing() {
    briefSeq++;
    if (briefPlay) {
      const b = briefPlay; briefPlay = null; b.closed = true;
      try { b.ac?.abort(); } catch { /* aborted */ }
      stopAudio(b);
      closeCtx(b.outCtx);
      emitBriefingState(false);
    }
    if (cur && !cur.closed && cur.ws?.readyState === 1) sendBargeIn();
  }
  async function playBriefing(botId) {
    if (cur && !cur.closed && cur.ws?.readyState === 1) {
      cur.briefingActive = true;
      emitBriefingState(true);
      stopAudio(cur);
      cur.ws.send(JSON.stringify({ type: "play_briefing" }));
      return { ok: true, mode: "call" };
    }
    stopBriefing();
    const mySeq = briefSeq;
    const ac = typeof AbortController === "function" ? new AbortController() : null;
    const Ctx = window.AudioContext || window.webkitAudioContext;
    const outCtx = Ctx ? new Ctx() : null;
    if (outCtx?.state === "suspended") void outCtx.resume?.().catch(() => {});
    const st = { ac, outCtx, sources: [], nextPlayAt: 0, chunkGen: 0, dropBelowGen: 0, closed: false, pausedPlayback: false, onIdle: () => { if (briefPlay === st && st.doneFetching) stopBriefing(); }, doneFetching: false };
    briefPlay = st;
    const fetchJson = async (method, path, body) => {
      if (ac) {
        const opts = { method, credentials: "same-origin", signal: ac.signal, headers: {} };
        if (body !== undefined) { opts.headers["Content-Type"] = "application/json"; opts.body = JSON.stringify(body); }
        const r = await fetch(path, opts);
        const data = await r.json().catch(() => ({}));
        if (!r.ok) throw new Error(data.error || r.statusText);
        return data;
      }
      return MB.api(method, path, body);
    };
    try {
      const gen = await fetchJson("POST", "/api/briefing/generate", botId ? { botId } : {});
      if (briefSeq !== mySeq || briefPlay !== st || st.closed) return { ok: false, cancelled: true };
      const id = gen?.briefing?.id;
      if (!id) throw new Error(T("Create a Bot first."));
      const total = (gen.briefing.segments || []).length || 1;
      emitBriefingState(true, { briefing: gen.briefing });
      for (let i = 0; i < total; i++) {
        if (briefSeq !== mySeq || briefPlay !== st || st.closed) break;
        const data = await fetchJson("GET", `/api/briefing/${encodeURIComponent(id)}/audio?segment=${i}`);
        if (briefSeq !== mySeq || briefPlay !== st || st.closed) break;
        for (const ch of (data.chunks || [])) {
          if (ch.audio && st.outCtx) playPcm24k(st, decodeBase64Pcm(ch.audio));
        }
      }
      st.doneFetching = true;
      if (!st.sources.length && briefPlay === st) setTimeout(() => { if (briefPlay === st) stopBriefing(); }, 150);
      return { ok: true, mode: "standalone", briefing: gen.briefing, chunks: total };
    } catch (err) {
      if (briefPlay === st) stopBriefing();
      if (err?.name === "AbortError") return { ok: false, cancelled: true };
      throw err;
    }
  }

  function sendStop() { if (cur?.ws?.readyState === 1) { stopAudio(cur); cur.ws.send(JSON.stringify({ type: "stop" })); } }
  function sendBargeIn() { if (cur?.ws?.readyState === 1) { stopAudio(cur); cur.ws.send(JSON.stringify({ type: "barge_in" })); } }
  function sendUtterance(text, lang) { if (cur?.ws?.readyState === 1) cur.ws.send(JSON.stringify({ type: "utterance", text, lang: lang || "en-US" })); }
  function sendLocalUtterance(text, lang) { if (cur?.ws?.readyState === 1) cur.ws.send(JSON.stringify({ type: "local_utterance", text, lang: lang || "en-US" })); }
  function sendPlayBriefing() { if (cur?.ws?.readyState === 1) { stopAudio(cur); cur.ws.send(JSON.stringify({ type: "play_briefing" })); } }

  function stop() {
    if (!cur || cur.closed) return;
    const st = cur;
    st.closed = true;
    emitBriefingState(false);
    clearInterval(st.timer);
    if (st.raf) cancelAnimationFrame(st.raf);
    st.cleanupPtt?.();
    stopLocalRec(st);
    stopAudio(st);
    try { st.ws?.send(JSON.stringify({ type: "hangup" })); } catch { /* closed */ }
    try { st.ws?.close(); } catch { /* closed */ }
    try { st.inAnalyser?.disconnect(); st.outAnalyser?.disconnect(); st.proc?.disconnect(); closeCtx(st.inCtx); closeCtx(st.outCtx); } catch { /* closed */ }
    st.stream?.getTracks().forEach((t) => t.stop());
    st.el?.remove();
    hideDock();
    hideTray();
    tellShell(null);
    window.MB?.emitCallLevel?.(0);
    document.documentElement.classList.remove("vc-lock");
    cur = null;
  }

  document.addEventListener("vb-call-open", () => { if (cur && !cur.closed && !cur.el) reopen(); });
  const root = window.MB || (window.MB = {});
  root.voiceV2 = { start, stop, reopen, minimise, mute: (on) => cur && !cur.closed && setMuted(cur, on === undefined ? !cur.muted : !!on), active, sendUtterance, sendLocalUtterance, sendStop, sendBargeIn, sendPlayBriefing, playBriefing, stopBriefing, decodeBase64Pcm, events: () => (cur ? [...cur.events] : []) };
})();
