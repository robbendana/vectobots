// Feature: talk to a group chat or a Huddle out loud ("walkie-talkie").
// Your words are written by the browser's speech recognition and sent like typed words (so @names, quotes and every rule of the chat apply).
// Each Bot answers with its own model and memory, through the chat's normal path. The answers are read aloud one sentence at a time,
// each Bot in its own voice, and you can cut in. Everything also appears as text in the chat. The 1-on-1 call is in voice.js.
(() => {
  "use strict";
  const { esc } = MB;
  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  const SYN = window.speechSynthesis;
  const PHONE = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9.5"/><path d="M7 10.5v3M9.5 8.5v7M12 6.5v11M14.5 8.5v7M17 10.5v3"/></svg>';
  const HANG = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M3.5 14.5c5-4.5 12-4.5 17 0l-1.5 2.8-3.6-1.2v-2.4a9 9 0 0 0-6.8 0v2.4l-3.6 1.2z"/></svg>';
  const MIC = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/></svg>';
  const MICOFF = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M4 4l16 16"/></svg>';
  const KIND = { groups: { text: "#gc-text", form: "#gc-form", view: "group", path: (id) => `/api/groups/${encodeURIComponent(id)}` },
                 huddles: { text: "#hd-text", form: "#hd-form", view: "huddle", path: (id) => `/api/huddles/${encodeURIComponent(id)}` },
                 rooms: { text: 'textarea[id^="rm-tell-"]', form: "form.rm-tell", view: "room", path: (id) => `/api/rooms/${encodeURIComponent(id)}`, chat: (id) => `/api/rooms/${encodeURIComponent(id)}/chat?limit=30` } };

  let T = null; // the talk in progress

  // ---------- Voices: one per Bot, from the ones this device has ----------
  const hash = (s) => { let h = 0; for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) >>> 0; return h; };
  function voiceFor(botId) {
    const all = SYN ? SYN.getVoices() : [];
    const lang = (window.MBI18N ? MBI18N.lang : (navigator.language || "en").slice(0, 2)).toLowerCase();
    const pool = all.filter((v) => v.lang.toLowerCase().startsWith(lang));
    const list = (pool.length ? pool : all).slice().sort((a, b) => a.name.localeCompare(b.name));
    const h = hash(botId);
    return { voice: list.length ? list[h % list.length] : null, pitch: 0.9 + ((h >> 3) % 5) * 0.06 };
  }
  const sentences = (t) => (String(t).replace(/\s+/g, " ").trim().match(/[^.!?]+[.!?]*["')\]]*\s*/g) || []).map((x) => x.trim()).filter(Boolean);
  const plain = (t) => String(t).replace(/```[\s\S]*?```/g, " ").replace(/https?:\/\/\S+/g, " ").replace(/[*_`#>]/g, "").replace(/\[([^\]]*)\]\([^)]*\)/g, "$1");

  // Each Bot reads its message in its own live voice (the same Gemini Live voices as a one-Bot call). If that cannot start (no key, offline,
  // a refusal), this device's own voices read it instead, so a talk never goes silent.
  function speak(botId, text) {
    const said = sentences(plain(text));
    if (!said.length) return;
    if (T && T.spk) {
      const spoken = said.slice(0, 8).join(" ").slice(0, 1200);
      T.spk.say(botId, spoken, {
        onstart: () => { if (T) { T.speaking = { botId, text: spoken }; mark("voice"); traceOut(); paint(); } },
        onend: () => { if (T) { T.lastSaid = { text: spoken, at: Date.now() }; } setTimeout(() => { if (T && T.spk && !T.spk.busy) { T.speaking = null; paint(); } }, 0); },
      }).then((ok) => {
        if (ok === false && T && T.spk && !T.spk.dead) {
          // Say once why, in plain words, so a talk that falls back to this device's voices is never a mystery.
          if (!T.saidWhy && !T.spk.noKey) { T.saidWhy = true; MB.toast(MB.t("Google's voice did not start, so this device reads instead. {0}", T.spk.why || ""), { kind: "error", ms: 9000 }); }
          speakLocal(botId, said);
        }
      }); // null = cut off on purpose: say nothing more
      return;
    }
    speakLocal(botId, said);
  }
  function speakLocal(botId, said) {
    if (!SYN || !T) return;
    const { voice, pitch } = voiceFor(botId);
    for (const s of said.slice(0, 12)) {
      const u = new SpeechSynthesisUtterance(s);
      if (voice) u.voice = voice;
      u.pitch = pitch; u.rate = (MB.voice?.status?.()?.speed) || 1;
      u.onstart = () => { T.speaking = { botId, text: s }; paint(); };
      u.onend = u.onerror = () => { if (!SYN.speaking && !SYN.pending) { T && (T.speaking = null); paint(); } };
      SYN.speak(u);
    }
  }
  const silence = () => { try { SYN && SYN.cancel(); } catch { /* none */ } try { T && T.spk && T.spk.stop(); } catch { /* none */ } if (T) T.speaking = null; };

  function chirpSpeaker(preCtx) {
    let gen = 0, pending = 0, curSrc = null, curDone = null, curAc = null, outCtx = preCtx || null, chain = Promise.resolve();
    const stop = () => {
      gen++;
      try { curAc?.abort(); } catch { /* aborted */ }
      curAc = null;
      try { curSrc?.stop(); curSrc?.disconnect(); } catch { /* ended */ }
      curSrc = null;
      if (curDone) { const d = curDone; curDone = null; d(); }
    };
    const close = () => { stop(); try { if (outCtx && outCtx.state !== "closed") void outCtx.close().catch(() => {}); } catch { /* closed */ } outCtx = null; };
    const say = (botId, text, cb) => {
      pending++;
      return new Promise((resolve) => {
        const myGen = gen;
        chain = chain.catch(() => {}).then(async () => {
          if (myGen !== gen) return resolve(null);
          let ctx = outCtx;
          if (!ctx) {
            const Ctx = window.AudioContext || window.webkitAudioContext;
            if (!Ctx) return resolve(false);
            ctx = outCtx = new Ctx();
          }
          const ac = typeof AbortController === "function" ? new AbortController() : null;
          curAc = ac;
          try {
            const res = ac
              ? await fetch("/api/voice/v2/say", { method: "POST", credentials: "same-origin", signal: ac.signal, headers: { "Content-Type": "application/json" }, body: JSON.stringify({ botId, text }) }).then((r) => r.json().then((d) => { if (!r.ok) throw new Error(d.error || r.statusText); return d; }))
              : await MB.api("POST", "/api/voice/v2/say", { botId, text });
            if (curAc === ac) curAc = null;
            if (myGen !== gen) return resolve(null);
            if (!res?.audio) return resolve(false);
            const buf = MB.voiceV2?.decodeBase64Pcm ? MB.voiceV2.decodeBase64Pcm(res.audio) : null;
            if (!buf || buf.byteLength < 2) return resolve(false);
            const i16 = new Int16Array(buf), ab = ctx.createBuffer(1, i16.length, res.sampleRate || 24000), ch = ab.getChannelData(0);
            for (let i = 0; i < i16.length; i++) ch[i] = i16[i] / 32768;
            if (ctx.state === "suspended") await ctx.resume?.().catch(() => {});
            if (myGen !== gen) return resolve(null);
            cb?.onstart?.();
            await new Promise((done) => {
              if (myGen !== gen) return done();
              const src = ctx.createBufferSource();
              let settled = false;
              const finish = () => { if (settled) return; settled = true; clearTimeout(timer); if (curSrc === src) curSrc = null; if (curDone === finish) curDone = null; done(); };
              curDone = finish;
              const timer = setTimeout(() => { try { src.stop(); } catch {} finish(); }, Math.max(250, Math.ceil((ab.duration || 0.1) * 1000) + 250));
              curSrc = src; src.buffer = ab; src.connect(ctx.destination);
              src.onended = finish;
              try { src.start(); } catch { finish(); }
            });
            if (myGen === gen) cb?.onend?.();
            resolve(myGen === gen ? true : null);
          } catch {
            if (curAc === ac) curAc = null;
            if (myGen === gen) cb?.onend?.();
            resolve(myGen === gen ? false : null);
          }
        }).finally(() => { pending = Math.max(0, pending - 1); });
      });
    };
    return { say, stop, close, get busy() { return pending > 0; } };
  }

  // ---------- Words in: recognition, then the chat's own send ----------
  const APPROVAL_RE = /(?:^|[\s,!.:;-])(?:approve|confirm|allow|authorize|accept|grant|aprueba|confirma|autoriza|acepta|aprobar|confirmar|autorizar|aceptar)\b/i;
  const NEGATE_CLAUSE_RE = /\b(?:don'?t|didn'?t|doesn'?t|won'?t|can'?t|couldn'?t|do not|never|no)\s+(?:approve|confirm|allow|authorize|accept|grant|aprueba|confirma|autoriza|acepta)\b/i;
  const isApprovalSpeech = (text) => String(text || "").split(/[,;.]/).some((seg) => APPROVAL_RE.test(seg) && !NEGATE_CLAUSE_RE.test(seg));
  function escRe(s) { return s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"); }
  function findAddressedNames(text, names) {
    const out = [];
    for (const n of names) {
      const e = escRe(n);
      const startRe = new RegExp(`^(?:hey\\s+|hi\\s+|hola\\s+|oye\\s+)?${e}(?=[,.:;?!]|\\s|$)`, "i");
      const midRe = new RegExp(`(?:,\\s*|;\\s*|\\b(?:hey|hi|hola|oye)\\s+|@)${e}(?=[,.:;?!]|\\s|$)`, "i");
      if (startRe.test(text) || midRe.test(text)) out.push(n);
    }
    return out;
  }
  // "Scout, ..." or "..., Scout, ..." becomes "@Scout ..."; "everyone" or "todos" becomes "@all".
  function addressed(text, names, routedTargets) {
    const t = text.trim();
    if (routedTargets !== undefined && routedTargets !== null) {
      if (routedTargets.isEveryone) return /^@all\b/i.test(t) ? t : `@all ${t}`;
      if (!routedTargets.length) return t;
      const tags = routedTargets.map((id) => T?.members?.find((m) => m.id === id)?.name).filter(Boolean).map((n) => `@${n}`);
      if (tags.length === 1 && t.startsWith(tags[0])) return t;
      return tags.length ? `${tags.join(" ")} ${t}` : t;
    }
    const hits = findAddressedNames(t, names);
    if (hits.length === 1) {
      const hit = hits[0], e = escRe(hit);
      if (new RegExp(`^(?:hey\\s+|hi\\s+|hola\\s+|oye\\s+)?${e}(?=[,.:;?!]|\\s|$)`, "i").test(t)) {
        return `@${hit} ${t.replace(new RegExp(`^(?:hey\\s+|hi\\s+|hola\\s+|oye\\s+)?${e}\\b[,:]?\\s*`, "i"), "")}`.trim();
      }
      return t.startsWith("@" + hit) ? t : `@${hit} ${t}`;
    }
    if (hits.length > 1) return hits.map((n) => `@${n}`).join(" ") + ` ${t}`;
    if (/(?:^|[,;]\s*)(?:everyone|everybody|all of you|todos|a todos)\b/i.test(t)) {
      return `@all ${t.replace(/^(everyone|everybody|all of you|a todos|todos)\b[,:]?\s*/i, "")}`.trim();
    }
    return t;
  }

  // The words in, through Gemini Live (works wherever a one-Bot call works, including the installed phone app). The words come as whole
  // sentences; a short pause after the last one sends them together. If it cannot start, the browser's own speech recognition is tried.
  // How long each step took, from the owner's first words of a turn: heard (words written down), submit (pause over), sent (the chat took it),
  // line (the first Bot line showed up), voice (the first sound). Sent to the server log once the first sound starts. Numbers only, no words.
  function mark(k) { if (T && T.mk && T.mk[k] == null) T.mk[k] = Date.now(); }
  function traceOut() {
    const m = T && T.mk; if (!m || !m.t0 || m.out) return; m.out = true;
    const ms = {}; for (const k of ["heard", "submit", "sent", "line", "voice"]) if (m[k] != null) ms[k] = m[k] - m.t0;
    try { MB.api("POST", "/api/voice/trace", { kind: T.kind, path: T.input || "", ms }).catch(() => {}); } catch { /* none */ }
  }
  function onHeardLive(text) {
    if (!T || T.muted) return;
    const heard = text.trim(); if (!heard) return;
    if (T.speaking && overlap(heard, T.speaking.text) > 0.5) return; // a Bot's own voice coming back through the speaker is not you
    // Google writes the words down after a short pause, so the echo of a Bot that just finished can arrive late.
    if (T.lastSaid && Date.now() - T.lastSaid.at < 4000 && overlap(heard, T.lastSaid.text) > 0.6) return;
    if (T.speaking && heard.split(/\s+/).length >= 2) silence(); // you cut in
    if (!T.buf) T.mk = { t0: Date.now() }; // a new turn begins with the first words
    T.buf = (T.buf ? T.buf + " " : "") + heard; T.heard = T.buf; paint();
    if (T.mk) T.mk.heard = Date.now();
    clearTimeout(T.bufTimer);
    T.bufTimer = setTimeout(() => { const t = T && T.buf; if (!t) return; T.buf = ""; mark("submit"); submit(t); }, 900);
  }
  async function startV2Mic(mine) {
    if (!navigator.mediaDevices?.getUserMedia) return false;
    const Ctx = window.AudioContext || window.webkitAudioContext;
    if (!Ctx) return false;
    try {
      const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } });
      if (T !== mine) { stream.getTracks().forEach((t) => t.stop()); return true; }
      const ctx = new Ctx(), src = ctx.createMediaStreamSource(stream), proc = ctx.createScriptProcessor(2048, 1, 1);
      if (ctx.state === "suspended") void ctx.resume?.().catch(() => {});
      const zero = ctx.createGain(); zero.gain.value = 0;
      const rate = ctx.sampleRate || 48000;
      let buf = [], bufBytes = 0, speaking = false, voiced = 0, lastAt = 0;
      const to16k = (samples) => {
        const ratio = rate / 16000, n = Math.max(1, Math.floor(samples.length / ratio)), out = new Int16Array(n);
        for (let i = 0; i < n; i++) { const s = Math.max(-1, Math.min(1, samples[Math.floor(i * ratio)] || 0)); out[i] = s < 0 ? s * 32768 : s * 32767; }
        return new Uint8Array(out.buffer);
      };
      const flush = async () => {
        if (!buf.length || T !== mine) { buf = []; bufBytes = 0; return; }
        const pcm = new Uint8Array(bufBytes);
        let off = 0; for (const a of buf) { pcm.set(a, off); off += a.length; }
        buf = []; bufBytes = 0;
        let bin = ""; for (let i = 0; i < pcm.length; i += 4096) bin += String.fromCharCode(...pcm.subarray(i, i + 4096));
        try {
          const res = await MB.api("POST", "/api/voice/v2/stt", { pcmBase64: btoa(bin) });
          const txt = (res?.transcript || "").trim();
          if (!txt || T !== mine || T.muted) return;
          if (T.speaking && overlap(txt, T.speaking.text) > 0.5) return;
          if (T.lastSaid && Date.now() - T.lastSaid.at < 4000 && overlap(txt, T.lastSaid.text) > 0.6) return;
          T.heard = txt; paint(); void submit(txt);
        } catch { /* ignore clip error */ }
      };
      proc.onaudioprocess = (ev) => {
        if (T !== mine) return;
        if (T.muted) { speaking = false; voiced = 0; buf = []; bufBytes = 0; return; }
        const ch = ev.inputBuffer.getChannelData(0);
        let sum = 0; for (let i = 0; i < ch.length; i++) sum += ch[i] * ch[i];
        const rms = Math.sqrt(sum / ch.length), now = performance.now();
        if (rms > (T.speaking ? 0.036 : 0.018)) {
          if (!speaking) { speaking = true; voiced = 0; buf = []; bufBytes = 0; }
          voiced++; lastAt = now;
          const chunk = to16k(ch);
          buf.push(chunk); bufBytes += chunk.length;
          if (T.speaking && voiced >= 3) silence();
          if (bufBytes >= 1_200_000) { speaking = false; void flush(); }
        } else if (speaking) {
          const chunk = to16k(ch);
          buf.push(chunk); bufBytes += chunk.length;
          if (now - lastAt > 520 || bufBytes >= 1_200_000) { speaking = false; if (voiced >= 2) void flush(); else { buf = []; bufBytes = 0; } }
        }
      };
      src.connect(proc); proc.connect(zero); zero.connect(ctx.destination);
      T.v2Mic = {
        clear: () => { buf = []; bufBytes = 0; speaking = false; voiced = 0; },
        stop: () => { try { proc.disconnect(); zero.disconnect(); src.disconnect(); if (ctx.state !== "closed") void ctx.close().catch(() => {}); } catch {} stream.getTracks().forEach((t) => t.stop()); },
      };
      T.input = "v2";
      return true;
    } catch { return false; }
  }

  async function startInput() {
    const mine = T;
    const v2 = await MB.api("GET", "/api/voice/v2/status").catch(() => null);
    if (T !== mine) return;
    if (v2 && v2.engine === "v2" && v2.ready) {
      T.v2 = true;
      try { T.spk && T.spk.close(); } catch { /* none */ }
      T.spk = chirpSpeaker(T.outCtx);
      if (!(navigator.webdriver && SR) && (await startV2Mic(mine))) return;
      if (SR) { T.input = "sr"; startRec(); return; }
      MB.toast("Microphone access is blocked. Allow it in your browser settings.", { kind: "error", ms: 6000 });
      return end();
    }
    try {
      const l = await MB.voice.listen(onHeardLive, (why) => { if (T === mine) { MB.toast(why, { kind: "error", ms: 6000 }); end(); } });
      if (T !== mine) { l.end(""); return; }
      T.listener = l; T.input = "live"; if (T.muted) l.mute(true);
    } catch (e) {
      if (T !== mine) return;
      // The browser's own recognition is the way out only when Live voice is simply not set up here; any other reason is shown as it is.
      if (SR && e && e.noVoice) { T.input = "sr"; navigator.mediaDevices?.getUserMedia?.({ audio: true }).then((s) => s.getTracks().forEach((t) => t.stop())).catch(() => {}); startRec(); }
      else { MB.toast((e && e.message) || "The microphone didn't start.", { kind: "error", ms: 6000 }); end(); }
    }
  }

  function startRec() {
    if (!SR) return;
    const rec = new SR();
    rec.continuous = true; rec.interimResults = true; rec.lang = ((l) => ({ "en-US": "en-US", "es-MX": "es-MX" })[l] || (/^es\b/i.test(navigator.language || "") ? "es-MX" : "en-US"))((() => { try { return JSON.parse(localStorage.getItem("mb.voiceLang")); } catch { return localStorage.getItem("mb.voiceLang"); } })());
    rec.onresult = (e) => {
      if (!T || T.rec !== rec) return; // a late result after the talk ended
      let finalText = "", interim = "";
      for (let i = e.resultIndex; i < e.results.length; i++) (e.results[i].isFinal ? (finalText += e.results[i][0].transcript) : (interim += e.results[i][0].transcript));
      const heard = (finalText || interim).trim();
      if (!heard || T.muted) return;
      // The Bots' own voice coming back through the speaker is not you.
      if (T.speaking && overlap(heard, T.speaking.text) > 0.5) return;
      if (T.speaking && heard.split(/\s+/).length >= 2) { silence(); } // you cut in
      T.heard = heard; paint();
      if (finalText.trim()) submit(finalText.trim());
    };
    rec.onerror = (e) => { if (e.error === "not-allowed" || e.error === "service-not-allowed") { MB.toast("Microphone access is blocked. Allow it in your browser settings.", { kind: "error", ms: 6000 }); end(); } };
    rec.onend = () => { if (T && T.rec === rec && !T.muted) { try { rec.start(); } catch { /* restarting too soon */ } } };
    T.rec = rec;
    try { rec.start(); } catch { /* already running */ }
  }
  const overlap = (a, b) => { const x = new Set(b.toLowerCase().split(/\W+/).filter(Boolean)); const w = a.toLowerCase().split(/\W+/).filter(Boolean); return w.length ? w.filter((q) => x.has(q)).length / w.length : 0; };

  // Who will answer: the named Bot(s), a Sprint's lead, or nobody in particular (then no face shows thinking).
  function targetsOf(text, names) {
    if (T.kind === "rooms") return T.leadId ? [T.leadId] : [];
    const a = addressed(text, names);
    if (/^@all\b/i.test(a)) return T.members.map((m) => m.id);
    return T.members.filter((x) => new RegExp(`(?:^|\\s)@${escRe(x.name)}(?=[\\s,.:;?!]|$)`, "i").test(a)).map((m) => m.id);
  }
  const inMyChat = () => T && new RegExp(`[#&]view=${KIND[T.kind].view}(&|$)`).test(location.hash) && idNow() === T.id;
  function leave() { const name = T?.title || "the chat"; end(); MB.toast(`Talk ended because you left ${name}.`); }

  // Spoken words go out one send at a time. The chat ignores a send while another is still on its way, so each one waits its turn and is tried
  // again until the box empties (it was sent). Words are never piled up in the box: they stay in a line until they have been sent.
  async function submit(text) {
    if (!T) return;
    const mine = T;
    let routedTargets = null;
    if (T.v2 && T.kind !== "rooms") {
      try {
        const res = await MB.api("POST", "/api/voice/v2/boardroom/route", { memberIds: (T.members || []).map((m) => m.id), text });
        if (T !== mine) return;
        if (res?.approvalBlocked) {
          T.heard = ""; paint();
          return MB.toast(res.message || MB.t("Approvals only work on the card in chat. Please tap Approve or Deny on screen."), { kind: "error", ms: 6000 });
        }
        if (Array.isArray(res?.targetIds)) routedTargets = Object.assign([...res.targetIds], { isEveryone: !!res.isEveryone });
      } catch (err) {
        if (T !== mine) return;
        if (err?.status >= 400 && err?.status < 500) {
          T.heard = ""; paint();
          return MB.toast(err.message || MB.t("Approvals only work on the card in chat. Please tap Approve or Deny on screen."), { kind: "error", ms: 6000 });
        }
      }
    }
    if (routedTargets === null && needItems().length && isApprovalSpeech(text)) {
      T.heard = ""; paint();
      return MB.toast(MB.t("Approvals only work on the card in chat. Please tap Approve or Deny on screen."), { kind: "error", ms: 6000 });
    }
    (T.q = T.q || []).push({ text, routedTargets });
    pump();
  }
  function pump() {
    if (!T || T.pumping || !T.q || !T.q.length) return;
    const mine = T, k = KIND[T.kind];
    // Words only ever go to the chat this talk began in.
    if (!inMyChat()) return leave();
    T.pumping = true;
    const item = T.q.shift();
    const text = typeof item === "string" ? item : item.text;
    const routed = typeof item === "string" ? null : item.routedTargets;
    const names = T.members.map((m) => m.name);
    T.targets = routed !== null ? [...routed] : targetsOf(text, names);
    const out = T.kind === "rooms" ? text : addressed(text, names, routed); // a Sprint always goes to its lead
    T.heard = ""; T.thinking = true; paint();
    let draft = null, tries = 0;
    const step = () => {
      if (T !== mine) return;
      const ta = document.querySelector(k.text), form = document.querySelector(k.form);
      if (!inMyChat() || !ta || !form) { T.pumping = false; return leave(); }
      // What the owner is typing stays and comes back after the send (read again each try, so anything typed meanwhile is kept).
      if (ta.value !== out) draft = ta.value;
      else if (draft === null) draft = "";
      ta.value = out; ta.dispatchEvent(new Event("input", { bubbles: true }));
      window.__mbVoiceOut = out.trim(); // the chat marks this very message as spoken
      form.requestSubmit();
      let waited = 0;
      setTimeout(function check() {
        if (T !== mine) return;
        const t2 = document.querySelector(k.text);
        const sent = !t2 || t2.value !== out;
        if (sent) {
          mark("sent");
          if (t2 && draft && t2.value === "") { t2.value = draft; t2.dispatchEvent(new Event("input", { bubbles: true })); }
          setTimeout(() => { if (T === mine) { T.pumping = false; pump(); } }, 1200); return; // give the chat time to finish the send before the next one
        }
        if ((waited += 250) < 2000) return setTimeout(check, 250); // look again soon; the chat empties the box when its send went through
        if (++tries < 4) return step(); // still busy sending the last one: try again in a moment (never more than four tries)
        // Could not be sent in about 8 seconds: put the words back in the box for the owner to send, and say so.
        if (t2) { t2.value = (draft ? draft + "\n" : "") + out; t2.dispatchEvent(new Event("input", { bubbles: true })); }
        MB.toast("A spoken message could not be sent. It is waiting in the box.", { kind: "error", ms: 6000 });
        T.pumping = false; pump();
      }, 250);
    };
    step();
  }

  // ---------- Words out: what the Bots said since we began ----------
  // A group chat tells the page the moment it changes (a Bot's line arrives), so a reply is read without waiting for the next check.
  MB.on("group", (e) => { if (T && (T.kind === "groups" || T.kind === "vectocode") && String(e.groupId) === String(T.groupId || T.id)) poll(); });
  async function poll() {
    if (!T || T.polling) return;
    T.polling = true;
    try {
      const p = await MB.api("GET", KIND[T.kind].path(T.id));
      if (p.id && T.kind === "vectocode") T.groupId = p.id;
      if (p.name) { T.title = p.name; const el = T.el?.querySelector('[data-vt="title"]'); if (el) el.textContent = p.name; }
      T.members = (p.members || p.bots || []).map((m) => (typeof m === "string" ? { id: m, name: MB.bot(m)?.name || m } : { id: m.id || m.botId, name: m.name || MB.bot(m.id || m.botId)?.name || "" })).filter((m) => m.id);
      if (p.lead || p.leadId) T.leadId = p.lead || p.leadId;
      if (!T.members.length && p.leadId) T.members = [{ id: p.leadId, name: MB.bot(p.leadId)?.name || "" }];
      if (p.name && !T.shown) { const bid = T.leadId || T.members[0]?.id; if (bid) { T.shown = true; shell({ botId: bid, name: p.name, since: T.t0, muted: T.muted }); } }
      let fresh = [];
      if (T.kind === "groups" || T.kind === "vectocode") { // a project's team chat is a group chat: the Lead's replies read the same way
        const msgs = (p.messages || []).filter((m) => m.kind !== "system" && m.kind !== "pass" && m.kind !== "react");
        if (T.seen == null) T.seen = new Set(msgs.map((m) => m.id));
        fresh = msgs.filter((m) => !T.seen.has(m.id) && m.authorId != null).map((m) => ({ id: m.id, bot: m.authorId, text: m.fullText || m.text }));
        msgs.forEach((m) => T.seen.add(m.id));
      } else if (T.kind === "rooms") {
        const chat = await MB.api("GET", KIND.rooms.chat(T.id));
        const rows = (chat.items || []).filter((r) => r.kind === "lead" && r.botId);
        if (T.seen == null) T.seen = new Set(rows.map((r) => r.id));
        fresh = rows.filter((r) => !T.seen.has(r.id)).map((r) => ({ id: r.id, bot: r.botId, text: r.text }));
        fresh.forEach((f) => T.seen.add(f.id));
      } else {
        const asks = p.asks || [];
        if (T.seen == null) {
          T.seen = new Set();
          asks.forEach((a) => {
            (a.answers || []).forEach((x) => { if (x.line) T.seen.add(`a:${a.id}:${x.botId}:${x.round}`); });
            if (a.leadAnswer) T.seen.add(`l:${a.id}`);
          });
        }
        asks.forEach((a) => {
          (a.answers || []).forEach((x) => {
            const ak = `a:${a.id}:${x.botId}:${x.round}`;
            if (x.line && !T.seen.has(ak)) { T.seen.add(ak); fresh.push({ id: ak, bot: x.botId, text: x.line }); }
          });
          const lk = `l:${a.id}`;
          if (a.leadAnswer && !T.seen.has(lk)) { T.seen.add(lk); fresh.push({ id: lk, bot: p.leadId, text: a.leadAnswer }); }
        });
      }
      if (fresh.length) { T.thinking = false; mark("line"); }
      fresh.forEach((f) => { T.said = { bot: f.bot, text: f.text }; speak(f.bot, f.text); });
      T.working = T.kind === "huddles" ? (p.asks || []).slice(-1).some((a) => a.state && !["ready", "done", "closed"].includes(a.state) && !a.leadAnswer) : false;
      paint();
    } catch { /* try again */ }
    if (T) T.polling = false;
  }

  // ---------- The screen ----------
  function start(kind, id) {
    if (T) return;
    // One live voice at a time: a one-Bot call that is on (shrunk or not) must be hung up first, or the small bar would act on the wrong one.
    if (MB.getCall && MB.getCall()) return MB.toast("A call is on. Hang up first, then talk to the group.", { kind: "error", ms: 5000 });
    { const ta = document.querySelector(KIND[kind].text); if (!ta || ta.disabled || ta.readOnly) return MB.toast("Typing is off in this chat, so talking is off too.", { kind: "error" }); }
    if (!SR && !(MB.voice && MB.voice.listen)) return MB.toast("Talking to a group needs Chrome or Edge. Use the call button in a one-Bot chat instead.", { kind: "error", ms: 6000 });
    let spk = null; try { spk = MB.voice && MB.voice.speaker ? MB.voice.speaker() : null; } catch { /* this device's voices then */ } // made inside the tap: phones only allow sound from one
    const Ctx = window.AudioContext || window.webkitAudioContext;
    let outCtx = null; try { outCtx = Ctx ? new Ctx() : null; if (outCtx?.state === "suspended") void outCtx.resume?.().catch(() => {}); } catch { /* none */ }
    T = { spk, outCtx, kind, id, members: [], seen: null, muted: false, speaking: null, heard: "", thinking: false, said: null, log: [], t0: Date.now() };
    const el = document.createElement("div");
    el.className = "vc vt"; el.setAttribute("role", "dialog"); el.setAttribute("aria-label", "Talk to the chat");
    el.innerHTML = `
      <header class="vc-top"><button type="button" class="icon-btn vc-back" data-vt="min" title="Back to the chat. The talk stays on." aria-label="Back to the chat. The talk stays on."><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6"/></svg></button><span class="vc-meta"><span class="vc-live"><i></i><span data-vt="title">Talking</span></span><span class="vc-time" data-vt="time">0:00</span></span><span></span></header>
      <div class="vc-stage"><div class="vt-faces" data-vt="faces"></div><p class="vc-state" data-vt="state" aria-live="polite">Listening…</p>
        <div class="vt-need" data-vt="need"></div><div class="vc-cap" data-vt="cap"></div><p class="vp-note vt-tip">Say a Bot's name first to ask just that Bot, or say "everyone".</p></div>
      <footer class="vc-bar">
        <button type="button" class="vc-btn" data-vt="mute" aria-pressed="false"><span class="vc-ico">${MIC}</span><span class="vc-lab">Mute</span></button>
        <button type="button" class="vc-btn" data-vt="stop" disabled><span class="vc-ico">${HANG.replace("M3.5 14.5c5-4.5 12-4.5 17 0l-1.5 2.8-3.6-1.2v-2.4a9 9 0 0 0-6.8 0v2.4l-3.6 1.2z", "M7 7h10v10H7z")}</span><span class="vc-lab">Skip</span></button>
        <button type="button" class="vc-btn on" data-vt="cc" aria-pressed="true" title="Captions" aria-label="Captions"><span class="vc-ico">${CCI}</span><span class="vc-lab">Captions</span></button>
        <button type="button" class="vc-btn end" data-vt="end"><span class="vc-ico">${HANG}</span><span class="vc-lab">Hang up</span></button>
      </footer>`;
    if (kind === "rooms") el.querySelector(".vt-tip").textContent = "Your words go to the Sprint's lead Bot.";
    document.body.appendChild(el); T.el = el;
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-vt]"); if (!b) return;
      if (b.dataset.vt === "end") end();
      else if (b.dataset.vt === "min") { T.el.hidden = true; }
      else if (b.dataset.vt === "stop") { silence(); paint(); }
      else if (b.dataset.vt === "mute") toggleMute();
      else if (b.dataset.vt === "cc") setCaps(!T.caps);
      else if (b.dataset.vt === "wans") { const it = needItems().find((i) => String(i.id) === b.dataset.wid); if (it && MB.waiting?.answer) { b.disabled = true; answered.add(String(it.id)); Promise.resolve(MB.waiting.answer(it, +b.dataset.k)).finally(() => { if ((MB.waiting.ordered?.() || []).some((x) => String(x.id) === String(it.id))) answered.delete(String(it.id)); T && (T.needHtml = null); paintNeed(); }); } }
      else if (b.dataset.vt === "wopen") { const it = needItems().find((i) => String(i.id) === b.dataset.wid); if (it) { T.el.hidden = true; MB.waiting?.open?.(it); } }
    });
    // Sound must be unlocked inside the tap: a silent utterance does it.
    try { const u = new SpeechSynthesisUtterance(" "); u.volume = 0; SYN && SYN.speak(u); } catch { /* none */ }
    setCaps(ls("vbTalkCaps") !== "0");
    startInput();
    poll(); T.timer = setInterval(poll, T.kind === "groups" ? 4000 : 1500); T.tick = setInterval(paint, 500);
    paint();
    el.querySelector('[data-vt="end"]').focus({ preventScroll: true });
  }

  function toggleMute() {
    if (!T) return;
    T.muted = !T.muted;
    if (T.muted && T.v2Mic?.clear) T.v2Mic.clear();
    if (T.listener) T.listener.mute(T.muted);
    else if (T.input !== "sr") { /* still connecting: the mute is applied when it is ready */ }
    else if (T.muted) { try { T.rec.stop(); } catch { /* idle */ } } else startRec();
    if (T.shown) shell({ botId: T.leadId || T.members[0]?.id, name: T.title, since: T.t0, muted: T.muted }); // the small call bar shows the mute too
    paint();
  }
  // The small call bar (shown while the talk is shrunk) hangs up and mutes the talk through these; they answer false when no talk is on, so the one-Bot call takes over.
  MB.talkEnd = () => { if (!T) return false; end(); return true; };
  MB.talkMute = () => { if (!T) return false; toggleMute(); return true; };

  // Captions: the words of the talk on screen. Off hides them (the choice is remembered), so nothing streams while the owner looks elsewhere.
  const CCI = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="M10 10.2a2.2 2.2 0 1 0 0 3.6M16 10.2a2.2 2.2 0 1 0 0 3.6"/></svg>';
  const CCOFFI = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="M10 10.2a2.2 2.2 0 1 0 0 3.6M16 10.2a2.2 2.2 0 1 0 0 3.6M4 4l16 16"/></svg>';
  const tr = (x) => (window.MBI18N ? MBI18N.tr(x) : x);
  const ls = (k, v) => { try { if (v === undefined) return localStorage.getItem(k); localStorage.setItem(k, v); } catch { /* not remembered */ } return null; };
  function setCaps(on) {
    if (!T) return;
    T.caps = on; ls("vbTalkCaps", on ? "1" : "0");
    const b = T.el.querySelector('[data-vt="cc"]'), name = tr(on ? "Captions" : "Captions off");
    b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); b.title = name; b.setAttribute("aria-label", name);
    b.querySelector(".vc-ico").innerHTML = on ? CCI : CCOFFI;
    T.el.classList.toggle("nocc", !on);
  }

  // A Bot on this call that waits for the owner's OK: the card is on the call itself, so the talk never goes quiet while the OK sits in another screen.
  const answered = new Set(); // answered here: hidden until the list catches up
  const needItems = () => { const ids = new Set((T?.members || []).map((m) => m.id)); return (MB.waiting?.ordered ? MB.waiting.ordered() : (MB.waiting?.data?.() || {}).open || []).filter((i) => i.kind === "approval" && ids.has(i.botId) && !answered.has(String(i.id))); };
  function paintNeed() {
    const el = T?.el?.querySelector('[data-vt="need"]'); if (!el) return;
    const w = needItems();
    let h = "";
    if (w.length) {
      const it = w[0], opts = it.answerable && !MB.waiting?.needsDetail?.(it) ? (it.options || []).slice(0, 2) : [];
      h = `<div class="vt-needin"><b>${esc(w.length > 1 ? MB.t("{0} things need your OK", w.length) : MB.t("{0} is waiting for your OK", it.bot || ""))}</b><span class="vt-needt">${esc((w.length > 1 && it.bot ? `${it.bot}: ` : "") + (it.title || ""))}</span><div class="vt-needb">${opts.length ? opts.map((o, k) => `<button type="button" class="mb-btn${k ? "" : " primary"}" data-vt="wans" data-k="${k}" data-wid="${esc(String(it.id))}">${MB.serverText(o) || esc(o)}</button>`).join("") : `<span class="mb-sub">${esc(MB.t("Answer it in the Bot's chat after the call."))}</span>`}</div></div>`;
    }
    if (h !== T.needHtml) { T.needHtml = h; el.innerHTML = h; } // only when it changed: paint runs twice a second
  }
  MB.on("waitingData", () => { if (T && T.el) paintNeed(); });
  function paint() {
    if (!T || !T.el) return;
    const q = (k) => T.el.querySelector(`[data-vt="${k}"]`);
    const speaking = T.speaking && T.speaking.botId;
    q("faces").classList.toggle("has-speaker", !!speaking);
    const FS = T.members.length <= 3 ? 88 : T.members.length <= 6 ? 64 : 48;
    q("faces").style.setProperty("--f", FS + "px");
    const nextKeys = T.members.map((m) => { const b = MB.bot(m.id); if (!b) return null; const on = m.id === speaking;
      const face = on ? "idle" : T.thinking && (T.targets || []).includes(m.id) ? "thinking" : "idle";
      return { m, b, on, face, k: `${b.id}:${face}` }; }).filter(Boolean);
    const sig = nextKeys.map((x) => x.k).join("|");
    const box = q("faces");
    if (box.dataset.sig !== sig) {
      box.dataset.sig = sig;
      box.innerHTML = nextKeys.map(({ m, b, on, face }) =>
        `<span class="vt-m${on ? " on" : ""}" data-id="${esc(m.id)}" style="--c:${esc(b.color || "var(--text-2)")}"><span class="vt-ring">${MB.faceHtml(b, FS, face, { still: true, dot: false })}</span><b>${esc(b.name)}</b></span>`).join("");
    } else {
      for (const el of box.querySelectorAll(".vt-m")) {
        el.classList.toggle("on", el.dataset.id === speaking);
      }
    }
    q("stop").disabled = !speaking;
    paintNeed();
    q("state").textContent = T.muted ? "Microphone off" : speaking ? `${MB.bot(speaking)?.name || "A Bot"} is speaking…` : T.thinking ? "Thinking…" : "Listening…";
    const secs = (Date.now() - T.t0) / 1000;
    q("time").textContent = `${Math.floor(secs / 60)}:${String(Math.floor(secs % 60)).padStart(2, "0")}`;
    // The last few lines of the talk, both sides; a line is kept once it is finished.
    const live = T.heard ? { role: "user", text: T.heard } : null;
    const addLine = (l) => { const last = T.log[T.log.length - 1]; if (!last || last.role !== l.role || last.text !== l.text) T.log.push(l); };
    if (T.said && T.said !== T.pushedSaid) { T.pushedSaid = T.said; addLine({ role: "bot", bot: T.said.bot, text: T.said.text }); }
    if (!T.heard && T.lastHeard) { addLine({ role: "user", text: T.lastHeard }); T.lastHeard = ""; }
    if (T.heard) T.lastHeard = T.heard;
    const last0 = T.log[T.log.length - 1];
    const lines = [...T.log.slice(-3), ...(live && !(last0 && last0.role === "user" && last0.text === live.text) ? [live] : [])].slice(-3);
    const tail = (s, n) => { s = s.trim(); if (s.length <= n) return s; const cut = s.slice(-n); const i = cut.indexOf(" "); return "… " + (i > 0 ? cut.slice(i + 1) : cut); };
    q("cap").innerHTML = lines.map((l) => `<p class="t ${l.role === "user" ? "you" : "bot"}"><b>${l.role === "user" ? "You" : esc(MB.bot(l.bot)?.name || "")}</b><span>${esc(tail(l.text, 600))}</span></p>`).join("");
    const tip = T.el.querySelector(".vt-tip"); if (tip) tip.hidden = lines.length > 0;
    T.el.style.setProperty("--c", (speaking && MB.bot(speaking)?.color) || "var(--text-2)");
    T.el.style.setProperty("--g", speaking ? ".55" : T.thinking ? ".25" : ".1");
    const m = q("mute"); m.classList.toggle("on", T.muted); m.querySelector(".vc-ico").innerHTML = T.muted ? MICOFF : MIC; m.querySelector(".vc-lab").textContent = T.muted ? "Unmute" : "Mute";
    // Leaving the chat ends the talk.
    if (!inMyChat() || !document.querySelector(KIND[T.kind].text)) leave();
  }

  function shell(info) { try { if (typeof MB.setCall === "function") MB.setCall(info); } catch { /* shell not there */ } }
  document.addEventListener("vb-call-open", () => { if (T && T.el.hidden) { T.el.hidden = false; T.el.querySelector('[data-vt="end"]')?.focus({ preventScroll: true }); } });

  function end() {
    window.__mbVoiceOut = "";
    if (!T) return;
    shell(null);
    clearInterval(T.timer); clearInterval(T.tick);
    const rec = T.rec; T.rec = null; try { rec && rec.stop(); } catch { /* idle */ }
    clearTimeout(T.bufTimer);
    try { T.v2Mic && T.v2Mic.stop(); } catch { /* gone */ }
    try { T.listener && T.listener.end(""); } catch { /* gone */ }
    silence();
    try { T.spk && T.spk.close(); } catch { /* gone */ }
    try { if (T.outCtx && T.outCtx.state !== "closed") void T.outCtx.close().catch(() => {}); } catch { /* gone */ }
    const gone = T.el; T = null; gone.classList.add("out"); setTimeout(() => gone.remove(), 200);
  }

  // ---------- The Talk button, beside the mic in a group chat or Huddle ----------
  function place() {
    for (const [kind, k] of Object.entries(KIND)) {
      if (kind === "vectocode") continue; // the Code screen has its own "Talk to the team" button
      const form = document.querySelector(k.form);
      if (!form) continue;
      { const ex = form.querySelector(".vt-btn"), tx = document.querySelector(k.text); if (ex) { ex.disabled = !tx || tx.disabled || tx.readOnly; continue; } }
      const mic = form.querySelector(".composer-mic");
      if (!mic) continue;
      const ta0 = document.querySelector(k.text); const off = !ta0 || ta0.disabled || ta0.readOnly;
      const b = document.createElement("button");
      b.disabled = off; b.type = "button"; b.className = "icon-btn vt-btn"; b.title = "Talk"; b.setAttribute("aria-label", "Talk"); b.innerHTML = PHONE;
      b.addEventListener("click", () => start(kind, idNow()));
      mic.before(b);
    }
  }
  const idNow = () => { const m = location.hash.match(/[#&]id=([\w-]+)/); return m ? decodeURIComponent(m[1]) : null; };
  let raf = 0;
  new MutationObserver(() => { cancelAnimationFrame(raf); raf = requestAnimationFrame(place); }).observe(document.body, { childList: true, subtree: true });
  place();
  if (SYN && SYN.addEventListener) SYN.addEventListener("voiceschanged", () => {});
  // Reusable: another screen (VectoCode later) registers where its text box, form and Bots are, then calls start(kind, id).
  //   register(kind, { text, form, view, path(id), chat?(id) })  — see KIND above for the three that exist.
  MB.voiceTalk = { active: () => !!T, start, end, sendText: (t) => submit(t), register: (kind, cfg) => { KIND[kind] = cfg; place(); } };
})();
