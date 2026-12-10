// Feature: live voice. A call button in a Bot's chat opens a live two-way call with the Bot's face on screen.
// 1-on-1: the browser talks straight to the voice provider (Gemini Live) with a one-use token the server mints
// (see server/src/features/voice.rs). The server never carries the audio. What is said is written into the chat as text.
(() => {
  "use strict";
  const { esc } = MB;

  const PHONE = svg('<circle cx="12" cy="12" r="9.5"/><path d="M7 10.5v3M9.5 8.5v7M12 6.5v11M14.5 8.5v7M17 10.5v3"/>');
  const HANG = svg('<path d="M3.5 14.5c5-4.5 12-4.5 17 0l-1.5 2.8-3.6-1.2v-2.4a9 9 0 0 0-6.8 0v2.4l-3.6 1.2z"/>');
  const MIC = svg('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/>');
  const MICOFF = svg('<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M4 4l16 16"/>');
  const CCOFF = svg('<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="M10 10.2a2.2 2.2 0 1 0 0 3.6M16 10.2a2.2 2.2 0 1 0 0 3.6M4 4l16 16"/>');
  const XIC = svg('<path d="M6 6l12 12M18 6L6 18"/>');
  const CC = svg('<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="M10 10.2a2.2 2.2 0 1 0 0 3.6M16 10.2a2.2 2.2 0 1 0 0 3.6"/>');
  const CHEV = svg('<path d="M15 6l-6 6 6 6"/>');
  const POP = svg('<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><rect x="12" y="11.5" width="6" height="4.5" rx="1"/>');
  const GEAR = svg('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>');
  const PLAY = svg('<path d="M8 5.5v13l10-6.5z"/>');
  function svg(p) { return `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${p}</svg>`; }

  const money = (x) => (x > 0 && x < 0.01 ? "under $0.01" : `$${x.toFixed(2)}`);
  const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
  const b64 = {
    enc(bytes) { let s = ""; for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000)); return btoa(s); },
    dec(str) { const s = atob(str), a = new Uint8Array(s.length); for (let i = 0; i < s.length; i++) a[i] = s.charCodeAt(i); return a; },
  };

  let status = null;      // GET /api/voice
  // A clock that keeps its pace when the page is hidden: a worker posts every 100 ms (a beat every 20 s). Falls back to plain timers.
  function steadyClock(onTick, onBeat) {
    let w = null, a = null, b = null, stopped = false;
    const plain = () => { if (stopped || a) return; a = setInterval(onTick, 100); b = setInterval(onBeat, 20000); };
    try {
      const url = URL.createObjectURL(new Blob(['let n=0;setInterval(()=>{n++;postMessage(n%200===0?"b":"t")},100)'], { type: "text/javascript" }));
      w = new Worker(url); URL.revokeObjectURL(url);
      w.onmessage = (e) => { onTick(); if (e.data === "b") onBeat(); };
      w.onerror = () => { try { w.terminate(); } catch { /* gone */ } plain(); }; // a worker that fails later hands over to plain timers
    } catch { plain(); }
    return () => { stopped = true; try { w?.terminate(); } catch { /* none */ } clearInterval(a); clearInterval(b); };
  }
  let call = null;        // the call in progress
  // One plain line for why a call or a test failed. Google's own answer goes to the server log (never the key), not to the screen.
  function closeReason(code, reason) {
    const r = String(reason || "").toLowerCase();
    if (/billing|free tier/.test(r)) return "Google needs billing turned on for this key's project before it allows voice calls.";
    if (/not found|not supported/.test(r)) return "Google doesn't offer the live voice model to this key.";
    if (/\bquota\b|resource.?exhausted|rate.?limit|too many requests/.test(r)) return "Google says this key is out of quota or calling too fast. Wait a minute and try again.";
    if (/api key|expired|unauthenticated|token/.test(r)) return "Google didn't accept the call's one-use pass. Try again, and if it repeats, test the key in Settings, Voice.";
    if (/permission|not allowed|denied/.test(r)) return "This key isn't allowed to use Live voice. Use a key from Google AI Studio.";
    if (/not found|not supported|model/.test(r)) return "Google doesn't offer the live voice model to this key.";
    if (code === 1008) return "Google refused the call. Test the key in Settings, Voice to see why.";
    if (code === 1007) return "Google didn't accept the call setup. Please tell Claude.";
    if (code === 1011 || code === 1013 || code === 1012) return "Google is having trouble right now. Try again in a minute.";
    if (code === 1006 || code === 0) return "The connection to Google dropped. Check the internet and try again.";
    return "Google closed the call.";
  }
  function plainError(e) {
    const n = e && e.name;
    if (n === "NotAllowedError" || n === "SecurityError") return "The microphone is blocked. Allow it for this site in your browser settings, then call again.";
    if (n === "NotFoundError" || n === "OverconstrainedError") return "No microphone was found on this device.";
    if (n === "NotReadableError" || n === "AbortError") return "The microphone is busy. Close any other app using it and try again.";
    const m = (e && e.message) || "";
    if (/failed to fetch|networkerror|load failed/i.test(m)) return "Couldn't reach your VectoBots server. Check the connection and try again.";
    return m || "The call didn't start.";
  }
  // Words that ask where things stand: answered from the chat, not by a new run.
  const W = (alts) => new RegExp(`(?<![\\p{L}])(?:${alts})(?![\\p{L}])`, "iu");
  const STATUS_START = /^[\s¿¡"]*(so |and |okay |ok )?(is|are|was|did|has|have|any|still|do you|don'?t you|have you|got|what about|how'?s|how is|how are|what'?s|what is|ya|tienes|ya tienes|cómo|como|qué|que|listo|terminaste|ya terminó)(?![\p{L}])/iu;
  const STATUS_WORD = W("done|finish|finished|ready|status|going on|the issue|the problem|progress|any news|any update|updates?|update|answer|reply|have it|got it|hear back|results?|still (on|working)|listo|terminó|terminaste|terminado|actualizaci[oó]n|respuesta|cómo va|como va|qué pasó|que paso|qué pasa|que pasa|avance");
  const DO_WORD = W("write|make|create|send|draft|build|find|schedule|prepare|please|escribe|haz|crea|envía|manda|busca|prepara|por favor");
  const isStatus = (r) => { const t = String(r || "").trim(); return t.length > 0 && t.length <= 90 && STATUS_START.test(t) && STATUS_WORD.test(t) && !DO_WORD.test(t); };
  // A transcript that is mostly another script (Korean, Chinese, Arabic...) is a mis-hearing: the owner speaks English or Spanish only.
  const foreign = (s) => { const L = String(s).match(/\p{L}/gu) || []; if (!L.length) return false; const lat = String(s).match(/\p{Script=Latin}/gu) || []; return lat.length / L.length < 0.6; };
  // A bare "okay" or "thanks" is not worth a chat message or a run.
  const ASKS = /\?[\s*_\p{Extended_Pictographic}]*$/u;
  // The words that can ANSWER a question the Bot just asked (the other filler, like thanks or um, never does).
  const ANSWER = /^(yes|yeah|yep|no|nope|ok(ay)?|all right|alright|sure|go ahead|do it|s[ií]|vale|claro|bueno|listo|perfecto|adelante)[\s.!?,¡¿]*$/i;
  const ACK = /^(?:(ok(ay)?|all right|alright|yeah|yep|yes|no|sure|thanks?|thank you|bye|goodbye|hmm+|uh+|um+|mm+|right|got it|good|great|cool|vale|s[ií]|gracias|ya|bueno|claro|listo|ad[ií]os|perfecto|muy bien)[\s.!?,¡¿]*)+$/i;
  function report(where, code, reason) { try { MB.api("POST", "/api/voice/fault", { where, code: code || 0, reason: String(reason || "").slice(0, 300) }).catch(() => {}); } catch { /* none */ } }

  async function loadStatus() { try { status = await MB.api("GET", "/api/voice"); } catch { /* not there */ } return status; }

  function openVoiceWs(sess, alt) {
    if (sess.protocol === "realtime") {
      const sub = sess.provider === "xai"
        ? [`xai-client-secret.${sess.token}`]
        : ["realtime", `openai-insecure-api-key.${sess.token}`, "openai-beta.realtime-v1"];
      return new WebSocket(sess.wsUrl, sub);
    }
    const url = alt && sess.wsUrl.includes(".v1beta.") ? sess.wsUrl.replace(".v1beta.", ".v1alpha.") : sess.wsUrl;
    return new WebSocket(`${url}?access_token=${encodeURIComponent(sess.token)}`);
  }

  // ---------- The call: microphone in, speech out, the provider in between ----------
  const WORKLET = `class P extends AudioWorkletProcessor{process(i){const c=i[0]&&i[0][0];if(c)this.port.postMessage(c.slice(0));return true}}registerProcessor("cap",P)`;

  class Call {
    constructor(bot, sess) {
      this.bot = bot; this.sess = sess; this.speed = (sess && sess.speed) || 1;
      this.t0 = 0; this.turns = []; this.posted = 0; this.mine = new Set();
      this.handle = null; this.closing = false; this.muted = false; this.listeners = new Set();
      this.prompt = 0; this.resp = 0; this.pending = 0; this.userSpoke = false; this.lastVoice = 0;
      this.next = 0; this.sources = new Set(); this.lvlIn = 0; this.lvlOut = 0; this.reconnects = 0; this.state = "connecting";
      this.inBuf = []; this.inLen = 0; this.interim = ""; this.awaitUser = 0; this.lastAudio = 0;
      this.unread = []; this.quietNext = 0; this.traceVoice = 0; this.botAsked = false;
    }
    on(fn) { this.listeners.add(fn); }
    emit() { this.listeners.forEach((fn) => { try { fn(this); } catch (e) { console.error(e); } }); }
    set(state) { if (this.state !== state) { this.state = state; this.emit(); } }

    // Must run inside the tap: phones allow the microphone and sound only from a tap.
    prepare() {
      const AC = window.AudioContext || window.webkitAudioContext;
      this.out = new AC({ sampleRate: 24000 });
      this.inCtx = new AC();
      this.out.resume?.(); this.inCtx.resume?.();
    }
    // Asked first, before the token: the token must be used within a minute, and a slow answer to the microphone question must not eat it.
    async mic() {
      this.stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 } });
    }
    get isRealtime() { return this.sess?.protocol === "realtime"; }

    async open() {
      this.analyserOut = this.out.createAnalyser(); this.analyserOut.fftSize = 512;
      this.analyserOut.connect(this.out.destination);
      const src = this.inCtx.createMediaStreamSource(this.stream);
      this.analyserIn = this.inCtx.createAnalyser(); this.analyserIn.fftSize = 512;
      src.connect(this.analyserIn);
      const targetRate = this.isRealtime ? 24000 : 16000;
      this.chunkSamples = this.isRealtime ? 2400 : 1600;
      this.ratio = this.inCtx.sampleRate / targetRate;
      const feed = (f) => this.capture(f);
      if (this.inCtx.audioWorklet) {
        const url = URL.createObjectURL(new Blob([WORKLET], { type: "application/javascript" }));
        await this.inCtx.audioWorklet.addModule(url); URL.revokeObjectURL(url);
        const node = new AudioWorkletNode(this.inCtx, "cap");
        node.port.onmessage = (e) => feed(e.data);
        const mute = this.inCtx.createGain(); mute.gain.value = 0; // keeps the graph pulling without playing the mic back
        src.connect(node); node.connect(mute); mute.connect(this.inCtx.destination);
        this.node = node;
      } else {
        const node = this.inCtx.createScriptProcessor(4096, 1, 1);
        node.onaudioprocess = (e) => feed(new Float32Array(e.inputBuffer.getChannelData(0)));
        const mute = this.inCtx.createGain(); mute.gain.value = 0;
        src.connect(node); node.connect(mute); mute.connect(this.inCtx.destination);
        this.node = node;
      }
      await this.connect(false);
      this.t0 = Date.now();
      // The 100 ms tick and the 20 s beat run from a worker's clock: a hidden tab (or a popped-out call with the page behind other windows) slows
      // the page's own timers, but not a worker's. The sound itself runs on the audio thread and is not affected.
      this.beatFails = 0;
      const beat = async () => {
        if (this.closing) return;
        try {
          const r = await MB.api("POST", "/api/voice/beat", { callId: this.sess.callId });
          this.beatFails = 0;
          if (r && r.ended) this.end("The server closed this call, so it is over.");
        } catch {
          if (++this.beatFails >= 3) this.end("Lost contact with the server, so the call ended.");
        }
      };
      this.stopClock = steadyClock(() => this.watch(), beat);
      this.onHide = () => { if (this.closing) return; try { navigator.sendBeacon("/api/voice/end", new Blob([JSON.stringify({ callId: this.sess.callId, seconds: (Date.now() - this.t0) / 1000, promptTokens: this.prompt, responseTokens: this.resp })], { type: "application/json" })); } catch { /* none */ } };
      addEventListener("pagehide", this.onHide);
      // Keep the screen on during the call, and ask again when the page comes back.
      this.onVisible = () => { if (document.visibilityState === "visible" && !this.closing) this.keepAwake(); };
      document.addEventListener("visibilitychange", this.onVisible);
      this.keepAwake();
      this.startChat();
    }

    // The chat is the source of truth. Whatever the Bot's real run posts while the call is on is kept here, so the voice sees it even when it
    // was not waiting for it (a result that landed before the owner asked, or after the voice moved on), and says it in its own turn.
    startChat() {
      const onMsg = (e) => {
        const m = e && e.message;
        if (!m || m.botId !== this.bot.id || m.role !== "bot" || m.error || m.voice) return;
        const t = String(m.text || "").trim();
        // When the Bot's last real line asks the owner something, a bare yes, no or okay is the answer, not filler.
        if (t && !this.mine.has(t)) this.botAsked = !m.question && ASKS.test(t);
        if (m.question) return;
        if (!t || this.mine.has(t) || this.unread.some((u) => u.id === m.id)) return;
        this.unread.push({ id: m.id, text: t });
        if (this.unread.length > 6) this.unread.shift();
      };
      (MB._listeners.message ||= []).push(onMsg);
      const timer = setInterval(() => this.pushUnread(), 1000);
      MB.api("GET", `/api/bots/${encodeURIComponent(this.bot.id)}/messages`).then((l) => { const r = (l || []).filter((m) => m.role === "bot" && !m.voice && !m.error && String(m.text || "").trim()); const m = r[r.length - 1]; if (m && !this.mine.has(String(m.text).trim()) && this.botAsked === false && !this.unread.length && !m.question && Date.now() - Number(m.at || 0) < 600000) this.botAsked = ASKS.test(String(m.text).trim()); }).catch(() => {});
      this.stopChat = () => { clearInterval(timer); const l = MB._listeners.message; const i = l ? l.indexOf(onMsg) : -1; if (i >= 0) l.splice(i, 1); };
    }
    // The owner's request (and the voice's side of this exchange) stay out of the chat: the request is sent to the chat as the owner's own words, or answered from it.
    markRelay() {
      this.relayed = true;
      // The request's own words may not be here yet (they can come at the end of the sentence): mark them when they arrive.
      const lastT = this.turns[this.turns.length - 1];
      // Only wait for them when no unsent owner line is already here (the voice may have said something before the call).
      const unsent = this.turns.slice(this.posted).some((t) => t.role === "user");
      if ((!lastT || lastT.role !== "user") && !unsent) this.awaitUser = Date.now();
      for (let i = this.turns.length - 1; i >= 0; i--) { if (this.turns[i].role === "user" && this.awaitUser) break; this.turns[i].skip = true; if (this.turns[i].role === "user") break; }
    }
    // A bare okay / thanks is filler, except a yes, no or okay that answers the Bot's open question.
    isAck(x) { return ACK.test(x) && !(this.botAsked && ANSWER.test(x)); }
    takeUnread() { const t = this.unread.map((u) => u.text).join("\n\n").slice(0, 2500); this.unread = []; return t; }
    // A call note the voice answers out loud. What it says in answer is not posted to the chat (the chat already has the words, or a filler is not worth a message).
    // What the voice says next (its answer to a note, or its reading of a chat result) is not posted: the chat already has it, or a filler is not worth a message.
    hideSpeech() { const l = this.turns[this.turns.length - 1]; if (l && l.role === "bot" && !l.done && this.turns.indexOf(l) >= this.posted) l.skip = true; this.quietNext = Date.now(); }
    noteSay(text) {
      this.hideSpeech();
      if (this.isRealtime) {
        this.send({ type: "conversation.item.create", item: { type: "message", role: "user", content: [{ type: "input_text", text }] } });
        this.send({ type: "response.create" });
      } else {
        this.send({ realtimeInput: { text } });
      }
    }
    pushUnread() {
      if (this.closing || !this.live || !this.unread.length || this.pending > 0 || this.speaking || this.muted || this.state === "reconnecting") return;
      const now = Date.now();
      if ((this.userSpoke && now - this.lastVoice < 2500) || now - this.lastAudio < 1500) return;
      const t0 = now, text = this.takeUnread();
      this.noteSay(`[Chat note, not from the owner] Your own work just finished and you posted this in the chat. Tell the owner the gist now, in first person, in a few short sentences, in the language they use. Do not read this note aloud, and do not call any tool. What you posted: "${text}"${this.botAsked ? " This asks the owner a question: if they answer it, even with a bare yes, no or okay, call ask_bot with their answer." : ""}`);
      this.traceVoice = t0; this.traceKind = "note";
    }
    // Questions about where things stand are answered from what the chat already shows, never by a new run.
    async answerFromChat(request, heard) {
      if (!isStatus(request)) return null; // new work always goes to the real run
      if (this.unread.length) return this.takeUnread();
      let lines = [];
      try { lines = (await MB.api("GET", `/api/bots/${encodeURIComponent(this.bot.id)}/messages`)) || []; } catch { return null; }
      const mineNot = lines.filter((m) => m.role === "bot" && !m.voice && !m.error && String(m.text || "").trim() && !this.mine.has(String(m.text).trim()));
      const newest = mineNot[mineNot.length - 1];
      if (newest && newest.question && !(newest.question.picked >= 0)) return "I am waiting for your answer on a card in the chat. Open the chat and tap it.";
      const real = mineNot.filter((m) => !m.question);
      const last = real[real.length - 1];
      const busy = this.pending > 0 || !!(MB.bots().find((b) => b.id === this.bot.id)?.working);
      const age = last && last.at ? Date.now() + (window.__vcAgeShift || 0) - Number(last.at) : 0, // __vcAgeShift: set only by the test, to pretend time has passed
         mins = Math.round(age / 60000);
      if (last && !busy && mins >= 10) return `I have nothing running. The last thing I posted was ${mins >= 120 ? `${Math.round(mins / 60)} hours` : `${mins} minutes`} ago, so it is not new: ${String(last.text).trim().slice(0, 600)}`;
      if (last && String(last.text).length < 2500) return `${busy ? "I am still working, and this is the latest thing I posted" : "This is the latest thing I posted"}: ${String(last.text).trim().slice(0, 1800)}`;
      return busy ? "I am still working on it. Nothing new in the chat yet." : "I do not see anything new in the chat yet.";
    }


    async keepAwake() { try { if (navigator.wakeLock) this.wake = await navigator.wakeLock.request("screen"); } catch { /* not allowed here */ } }

    connect(resume, alt) {
      return new Promise((resolve, reject) => {
        const s = this.sess;
        const ws = openVoiceWs(s, alt);
        this.ws = ws; let ready = false;
        const failTimer = setTimeout(() => { if (!ready) { try { ws.close(); } catch { /* gone */ } report("connect-timeout", 0, ""); reject(new Error("The voice service didn't answer in time. Check the internet and try again.")); } }, 12000);
        ws.onopen = () => {
          if (s.protocol === "realtime") {
            ws.send(JSON.stringify({ type: "session.update", session: s.setup }));
          } else {
            const setup = JSON.parse(JSON.stringify(s.setup));
            if (resume && this.handle) setup.sessionResumption = { handle: this.handle };
            ws.send(JSON.stringify({ setup }));
          }
        };
        ws.onmessage = async (ev) => {
          let m;
          try { m = JSON.parse(typeof ev.data === "string" ? ev.data : await ev.data.text()); } catch { return; }
          if ((m.setupComplete || m.type === "session.created" || m.type === "session.updated") && !ready) { ready = true; clearTimeout(failTimer); this.live = true; this.set(this.muted ? "muted" : "listening"); resolve(); }
          if (!ready && m.type === "error") { clearTimeout(failTimer); try { ws.close(); } catch { /* gone */ } return reject(new Error(m.error?.message || "Voice connection failed.")); }
          if (CAPLOG) capLog(this, m);
          this.message(m);
        };
        ws.onerror = () => { /* the close that follows carries the code and the reason */ };
        ws.onclose = (ev) => {
          clearTimeout(failTimer);
          if (!ready) {
            report("connect-closed" + (alt ? "-v1alpha" : ""), ev.code, ev.reason);
            // The socket closed before setup: try the other API version once.
            if (!alt && !this.closing && s.protocol !== "realtime" && s.wsUrl.includes(".v1beta.")) return this.connect(resume, true).then(resolve, reject);
            return reject(new Error(closeReason(ev.code, ev.reason)));
          }
          if (this.closing || ws !== this.ws) return;
          if (ev.code !== 1000) report("call-closed", ev.code, ev.reason);
          // Dropped in the middle: pick up again with the saved handle, a couple of times.
          if (this.handle && this.reconnects < 3) { this.reconnects++; this.live = false; this.set("reconnecting"); this.connect(true).catch((e) => this.end(e.message || "The call dropped.")); }
          else this.end(ev.code === 1000 || ev.code === 1005 ? "The call ended." : closeReason(ev.code, ev.reason));
        };
      });
    }

    send(o) { if (this.ws && this.ws.readyState === 1) this.ws.send(JSON.stringify(o)); }

    // Microphone frames: sent in about 100 ms PCM16 pieces (16 kHz Gemini, 24 kHz OpenAI/xAI).
    capture(f) {
      if (!this.live || this.muted) return;
      for (let i = 0; i < f.length; i++) this.inBuf.push(f[i]);
      const chunkSamples = this.chunkSamples || 1600, need = Math.round(chunkSamples * this.ratio);
      while (this.inBuf.length >= need) {
        const chunk = this.inBuf.splice(0, need), out = new Int16Array(chunkSamples);
        for (let i = 0; i < chunkSamples; i++) {
          const a = Math.floor(i * this.ratio), b = Math.max(a + 1, Math.floor((i + 1) * this.ratio));
          let sum = 0; for (let j = a; j < b && j < chunk.length; j++) sum += chunk[j];
          const v = Math.max(-1, Math.min(1, sum / (b - a)));
          out[i] = v < 0 ? v * 0x8000 : v * 0x7fff;
        }
        const payload = b64.enc(new Uint8Array(out.buffer));
        if (this.isRealtime) this.send({ type: "input_audio_buffer.append", audio: payload });
        else this.send({ realtimeInput: { audio: { data: payload, mimeType: "audio/pcm;rate=16000" } } });
      }
    }

    message(m) {
      if (this.isRealtime) {
        if (m.type === "input_audio_buffer.speech_started") { this.stopSpeech(); this.userSpoke = true; this.lastVoice = Date.now(); return; }
        if ((m.type === "response.audio.delta" || m.type === "response.output_audio.delta") && m.delta) { this.play(m.delta); return; }
        if (m.type === "conversation.item.input_audio_transcription.delta" && m.delta != null) { this.interim += m.delta; this.emit(); return; }
        if (m.type === "conversation.item.input_audio_transcription.completed" && m.transcript) { this.interim = ""; this.words("user", m.transcript); return; }
        if ((m.type === "response.audio_transcript.delta" || m.type === "response.output_audio_transcript.delta") && m.delta) { this.words("bot", m.delta); return; }
        if (m.type === "response.function_call_arguments.done") {
          let args = {}; try { args = JSON.parse(m.arguments || "{}"); } catch { args = {}; }
          this.tool({ id: m.call_id, name: m.name, args }); return;
        }
        if (m.type === "response.done") {
          const u = m.response?.usage;
          if (u) { this.prompt += u.input_tokens || 0; this.resp += u.output_tokens || 0; }
          this.flush(); return;
        }
        return;
      }
      if (m.usageMetadata) { this.prompt += m.usageMetadata.promptTokenCount || 0; this.resp += m.usageMetadata.responseTokenCount || 0; }
      if (m.sessionResumptionUpdate?.newHandle) this.handle = m.sessionResumptionUpdate.newHandle;
      if (m.goAway && this.handle) { /* the socket closes soon; onclose picks up with the handle */ }
      const sc = m.serverContent;
      if (sc) {
        if (sc.interrupted) this.stopSpeech();
        for (const p of sc.modelTurn?.parts || []) if (p.inlineData?.data) this.play(p.inlineData.data);
        // Some models send the owner's words as they are spoken, others only at the end of the sentence.
        if (sc.interimInputTranscription?.text != null) { this.interim = sc.interimInputTranscription.text; this.emit(); }
        if (sc.inputTranscription?.text) { this.interim = ""; this.words("user", sc.inputTranscription.text); }
        if (sc.outputTranscription?.text) this.words("bot", sc.outputTranscription.text);
        if (sc.turnComplete || sc.interrupted) this.flush();
      }
      if (m.toolCall) for (const fc of m.toolCall.functionCalls || []) this.tool(fc);
    }

    words(role, text) {
      const last = this.turns[this.turns.length - 1];
      // The owner's final words can land after the voice has started answering: file them before that answer, so the answer is not split in two.
      if (role === "user" && last && last.role === "bot" && !last.done && this.turns.indexOf(last) >= this.posted) {
        const prev = this.turns[this.turns.length - 2];
        if (prev && prev.role === "user" && !prev.done) prev.text += text;
        else {
          const skip = this.takeRelay();
          this.turns.splice(this.turns.length - 1, 0, { role, text, done: false, skip });
          if (!skip) this.relayed = false;
        }
        return this.emit();
      }
      if (last && last.role === role && !last.done) last.text += text;
      else {
        if (last) last.done = true;
        let skip = role !== "user" && (!!this.relayed || (this.quietNext > 0 && Date.now() - this.quietNext < 15000));
        if (role !== "user") this.quietNext = 0;
        if (role === "user") { skip = this.takeRelay(); if (!skip) this.relayed = false; }
        // While the real Bot is answering, the chat gets its answer, not the voice's reading of it.
        this.turns.push({ role, text, done: false, skip });
      }
      this.emit();
    }
    // True once, for the request's own words when they arrive just after the ask_bot call.
    takeRelay() { const w = this.awaitUser; this.awaitUser = 0; return !!w && Date.now() - w < 8000; }

    async flush() {
      this.interim = "";
      this.turns.forEach((t) => (t.done = true));
      let prevAck = false;
      for (const t of this.turns.slice(this.posted)) {
        const x = t.text.trim();
        if (t.role === "user") { prevAck = !t.skip && (this.isAck(x) || foreign(x)); if (prevAck) t.skip = true; else if (foreign(x)) t.skip = true; }
        else { if (prevAck && x.length < 140) t.skip = true; prevAck = false; }
      }
      if (this.botAsked && this.turns.slice(this.posted).some((t) => t.role === "user" && t.text.trim())) this.botAsked = false; // the owner has had their say
      const fresh = this.turns.slice(this.posted).filter((t) => t.text.trim() && !t.skip);
      this.posted = this.turns.length;
      if (!fresh.length) return;
      fresh.forEach((t) => this.mine.add(t.text.trim()));
      try { await MB.api("POST", "/api/voice/transcript", { botId: this.bot.id, turns: fresh.map((t) => ({ role: t.role, text: t.text.trim() })) }); } catch { /* the call goes on */ }
    }

    play(data) {
      const bytes = b64.dec(data), n = bytes.length >> 1, pcm = new Int16Array(bytes.buffer, bytes.byteOffset, n);
      const buf = this.out.createBuffer(1, n, 24000), ch = buf.getChannelData(0);
      for (let i = 0; i < n; i++) ch[i] = pcm[i] / 32768;
      const src = this.out.createBufferSource();
      src.buffer = buf; src.playbackRate.value = this.speed; src.connect(this.analyserOut);
      const at = Math.max(this.out.currentTime + 0.02, this.next);
      src.start(at); this.next = at + buf.duration / this.speed;
      this.sources.add(src); src.onended = () => this.sources.delete(src);
      this.userSpoke = false; this.lastAudio = Date.now();
      if (this.traceVoice) { const t = this.traceVoice; this.traceVoice = 0; try { MB.api("POST", "/api/voice/trace", { kind: "one", path: this.traceKind || "", ms: { sent: this.traceAt || 0, voice: Date.now() - t } }).catch(() => {}); } catch { /* none */ } this.traceAt = 0; }
    }
    stopSpeech() { this.sources.forEach((s) => { try { s.stop(); } catch { /* done */ } }); this.sources.clear(); this.next = 0; }
    get speaking() { return this.out && this.next > this.out.currentTime; }

    sendToolResult(fc, responseObj) {
      if (this.isRealtime) {
        const out = responseObj?.result != null ? String(responseObj.result) : JSON.stringify(responseObj || {});
        this.send({ type: "conversation.item.create", item: { type: "function_call_output", call_id: fc.id, output: out } });
        this.send({ type: "response.create" });
      } else {
        this.send({ toolResponse: { functionResponses: [{ id: fc.id, name: fc.name, response: responseObj, scheduling: "WHEN_IDLE" }] } });
      }
    }

    async tool(fc) {
      const heard = [...this.turns].reverse().find((t) => t.role === "user")?.text?.trim() || "";
      if (fc.name === "hand_off") return this.handOff(String(fc.args?.bot || ""), fc);
      if (fc.name !== "ask_bot") return this.sendToolResult(fc, { error: "Unknown tool" });
      const req = String(fc.args?.request || ""), T0 = Date.now();
      const reply = (result) => this.sendToolResult(fc, { result });
      // Never start work from words that are not English or Spanish (a mis-hearing) or from a bare okay.
      if (foreign(req)) { this.turns.forEach((t) => { if (t.role === "user" && foreign(t.text)) t.skip = true; }); this.hideSpeech(); return reply("I did not catch that. Ask the owner to say it again in English or Spanish."); }
      if (this.isAck(req.trim())) { this.hideSpeech(); return reply("Nothing to do. Just answer in a few words."); }
      let local = null;
      try { local = await this.answerFromChat(req, heard); } catch { local = null; }
      if (local) { this.markRelay(); this.hideSpeech(); this.traceVoice = T0; this.traceKind = "state"; this.traceAt = Date.now() - T0; return reply(local); }
      this.botAsked = false;
      if (this.pending++ === 0) this.pendingAt = Date.now();
      this.emit();
      // The request goes to the chat as the owner's own message, so the call's copy of it and the voice's side of this exchange stay out of the chat.
      this.markRelay();
      const filler = this.fillerWhileWaiting(String(fc.args?.request || ""));
      let result;
      try { result = await this.askBot(String(fc.args?.request || ""), heard); } catch (e) { result = `I couldn't start that. ${e.message || ""}`; }
      filler(); this.pending--; this.emit();
      this.traceVoice = T0; this.traceKind = "run"; this.traceAt = Date.now() - T0;
      reply(result);
    }

    // The voice put the owner through to another Bot by name.
    async handOff(name, fc) {
      const want = name.trim().toLowerCase();
      const to = MB.bots().find((b) => !b.hidden && b.id !== this.bot.id && String(b.name).trim().toLowerCase() === want);
      if (!to || this.switching) return this.sendToolResult(fc, { error: "There is no such Bot to put the owner through to." });
      return this.switchTo(to);
    }
    // The call goes on with a different Bot: the first call is ended and its words go to its own chat, a new one starts with the new Bot's voice,
    // personality and memory (the page, the clock and the microphone stay). If the new one cannot start, the call ends and says why.
    async switchTo(to) {
      if (this.switching || this.closing || to.id === this.bot.id) return;
      this.switching = true;
      const from = this.bot;
      const wait = (ms) => new Promise((r) => setTimeout(r, ms));
      try {
        for (let i = 0; i < 50 && this.speaking; i++) await wait(100);   // let the "putting you through" sentence finish
        for (let i = 0; i < 100 && this.pending > 0; i++) await wait(100); // and any request the Bot is still answering
        this.handing = to; this.live = false; this.set("connecting");
        await this.flush();
        const old = this.ws; this.ws = null; try { old?.close(); } catch { /* gone */ }
        try { await MB.api("POST", "/api/voice/end", { callId: this.sess.callId, seconds: (Date.now() - (this.segT0 || this.t0)) / 1000, promptTokens: this.prompt, responseTokens: this.resp }); } catch { /* logged unfinished */ }
        const sess = await MB.api("POST", "/api/voice/session", { botId: to.id });
        this.stopSpeech();
        Object.assign(this, { bot: to, sess, speed: sess.speed || 1, prompt: 0, resp: 0, handle: null, reconnects: 0, turns: [], posted: 0, pending: 0, relayed: false, awaitUser: 0, unread: [], quietNext: 0, botAsked: false, interim: "", trail: [], handed: { from: from.name, at: Date.now() }, segT0: Date.now(), filler: null });
        this.mine = new Set();
        await this.connect(false);
        this.handing = null;
        this.noteSay(`[Call note, not from the owner] You were just handed this call from ${from.name}. Say hello to the owner in one short sentence in your own voice and ask how you can help. Do not read this note aloud. Do not call any tool.`);
        tellShell({ botId: to.id, name: to.name, since: this.since, muted: this.muted });
        this.emit();
      } catch (e) {
        this.handing = null;
        this.end(`Couldn't put you through to ${to.name}. ${plainError(e)}`);
      } finally { this.switching = false; }
    }

    // While the Bot works the voice must never leave a long silence. Its own flavour (the Bot's saved temper) picks the lines, see voicelines.js:
    // a quick yes within about a second and a half, a progress line, one tip, then a line announcing a quiet stretch, after which it stays silent
    // until the answer is back (and speaks it, docked or not). Never while the owner or the voice is talking, never the same line twice in a session.
    fillerWhileWaiting(request) {
      const VL = window.VoiceLines; if (!VL) return () => {};
      const started = Date.now(); let k = 0, lastNudge = 0, quiet = false, acked = this.lastAudio >= started - 4000;
      const heardText = [...this.turns].reverse().find((t) => t.role === "user")?.text || "";
      const es = /^es/i.test(document.documentElement.lang || "") || /[¿¡áéíóúñ]|\b(el|la|los|las|que|por favor|necesito|puedes|hola|quiero|dame)\b/i.test(request + " " + heardText);
      const set = VL.L[es ? "es" : "en"], temper = (() => { try { return typeof temperOf === "function" ? temperOf(this.bot) : "steady"; } catch { return "steady"; } })();
      const fl = set[temper] || set.steady, topic = Object.keys(VL.TOPICS).find((t) => VL.TOPICS[t].test(request));
      const used = (VL.used = VL.used || new Set()), usedTips = (VL.usedTips = VL.usedTips || new Set());
      const pick = (arr) => { const fresh = arr.filter((x) => !used.has(x)); const pool = fresh.length ? fresh : arr; const x = pool[Math.floor(Math.random() * pool.length)]; used.add(x); return x; };
      const others = (() => { try { return MB.bots().filter((b) => b.id !== this.bot.id && !b.hidden && b.name && new RegExp(`\\b${b.name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\b`, "i").test(request)); } catch { return []; } })();
      const tip = () => {
        const ok = set.tips.filter((t) => !usedTips.has(t.id) && (!t.pip || canPip()));
        const m = ok.filter((t) => t.k && t.k.test(request)), pool = m.length ? m : ok.filter((t) => !t.k);
        if (!pool.length) return null; const t = pool[Math.floor(Math.random() * pool.length)]; usedTips.add(t.id); return t.t;
      };
      const say = (line) => this.noteSay(`[Call note, not from the owner] Say this to the owner now, as one short sentence in your own voice and personality, in first person. Keep the meaning, add no facts, and do not read this note aloud: "${line}" Then stop. Do not call any tool.`);
      const timer = setInterval(() => {
        if (this.closing || this.pending < 1 || this.muted || quiet || this.state === "reconnecting") return;
        const now = Date.now(), secs = Math.round((now - started) / 1000);
        if (this.speaking || (this.userSpoke && now - this.lastVoice < 2500) || now - lastNudge < 5000) return;
        if (!acked) {
          if (now - started < 1500) return;
          acked = true; lastNudge = now;
          return say(others.length ? pick(set.handoff).replace("{name}", others[0].name) : pick(fl.ack));
        }
        if (now - this.lastAudio < 3500) return;
        const line = (arr) => pick(arr).replace("{s}", String(secs));
        if (k === 0) { k++; lastNudge = now; return say(line(topic && set.topic[topic] ? [...set.topic[topic], ...fl.wait.slice(0, 1)] : fl.wait)); }
        if (k === 1) { if (secs < 11) return; k++; lastNudge = now; return say(tip() || line(fl.wait)); }
        if (k === 2) { if (secs < 19) return; k++; quiet = true; return say(pick(fl.quiet)); }
      }, 500);
      return () => clearInterval(timer);
    }

    // The request goes into the chat as the owner's own words, so the Bot answers with its own model and memory.
    askBot(text, heard) {
      return new Promise(async (resolve, reject) => {
        let sent = null, got = false, done = false, settled = null, polling = false;
        const texts = [], seen = new Set(), buffered = [], id = this.bot.id;
        const off = () => {
          MB.off?.("message", onMsg); MB.off?.("bot", onBot); MB.off?.("status", onStatus);
          clearInterval(poll); if (settled) { clearTimeout(settled); settled = null; }
          this.listeners.delete(guard);
        };
        const finish = (s) => { if (done) return; done = true; off(); clearTimeout(timer); resolve(s); };
        const settle = () => { if (!got || done || settled) return; settled = setTimeout(() => finish(texts.join("\n\n").slice(0, 3000)), 350); };
        const collect = (m) => {
          if (!m || m.botId !== id || m.role !== "bot" || m.voice) return;
          if (!sent) { buffered.push(m); return; }
          if (m.id <= sent.id || seen.has(m.id)) return;
          if (m.question) { finish("I am asking you something in the chat. Open the chat to answer."); return; } // a card needs a tap, not a voice
          const t = String(m.text || "").trim();
          if (!t || this.mine.has(t)) return; // our own call words
          seen.add(m.id); texts.push(m.text); got = true; this.unread = this.unread.filter((u) => u.id !== m.id);
          const b = MB.bots().find((x) => x.id === id);
          if (b && !b.working) settle();
        };
        const onMsg = (e) => collect(e && e.message);
        const onBot = (e) => { if (got && e?.bot?.id === id && !e.bot.working) settle(); };
        const onStatus = (e) => { if (got && e?.botId === id && !e.working) settle(); };
        const poll = setInterval(async () => {
          if (this.closing) return finish("");
          if (!sent || done || polling) return;
          polling = true;
          try {
            const [lines, botsList] = await Promise.all([
              MB.api("GET", `/api/bots/${encodeURIComponent(id)}/messages`),
              MB.api("GET", "/api/bots").catch(() => null),
            ]);
            if (Array.isArray(lines)) for (const m of lines) collect(m);
            if (done) return;
            const srvBot = Array.isArray(botsList) ? botsList.find((x) => x.id === id) : null;
            if (got && srvBot && !srvBot.working) settle();
          } catch { /* retry on next tick */ } finally { polling = false; }
        }, 2000);
        const guard = () => {};
        const timer = setTimeout(() => finish(got ? texts.join("\n\n").slice(0, 3000) : "I am still working on it. The answer is not in the chat yet. Tell the owner in a few words that you are working on it. Do not say what you are doing, checking or monitoring: you do not know that. The moment the answer is in the chat you will be told, and then you say it."), 100000);
        MB.off = MB.off || ((t, fn) => { const l = MB._listeners[t]; if (l) { const i = l.indexOf(fn); if (i >= 0) l.splice(i, 1); } });
        (MB._listeners.message ||= []).push(onMsg); (MB._listeners.bot ||= []).push(onBot); (MB._listeners.status ||= []).push(onStatus);
        try {
          sent = await MB.api("POST", "/api/voice/ask", { botId: id, request: text, said: heard });
          for (const m of buffered.splice(0)) collect(m);
        } catch (e) { off(); clearTimeout(timer); done = true; reject(e); }
      });
    }

    // Once every 100 ms: levels, the face's mood, the clock and the limits.
    watch() {
      this.lvlIn = level(this.analyserIn); this.lvlOut = level(this.analyserOut);
      if (levelFns.size) { const v = this.state === "speaking" ? this.lvlOut : this.state === "listening" ? this.lvlIn : 0; levelFns.forEach((fn) => { try { fn(v); } catch { /* a listener failing must not stop the call */ } }); }
      const now = Date.now();
      if (!this.muted && this.lvlIn > 0.06) { this.userSpoke = true; this.lastVoice = now; }
      let st = "listening";
      if (this.state === "reconnecting") st = "reconnecting";
      else if (this.muted) st = "muted";
      else if (this.pending > 0) st = "working";
      else if (this.speaking) st = "speaking";
      else if (this.userSpoke && now - this.lastVoice > 700) st = "thinking";
      this.set(st);
      this.emit();
      const secs = (now - this.t0) / 1000, est = (secs / 60) * (this.sess.perMinuteUsd || 0.023);
      const capMin = Math.min(this.sess.maxMinutes, 1130); if (secs >= capMin * 60) this.end(this.sess.maxMinutes < 1440 ? `The call reached its ${this.sess.maxMinutes} minute limit.` : "The call reached the longest a voice call can run (about 19 hours).");
      else if (this.sess.limitUsd > 0 && this.sess.spentInLimit + est >= this.sess.limitUsd) this.end("You reached the voice limit.");
    }

    mute(on) {
      this.muted = on; if (on) this.interim = "";
      if (on) {
        if (this.isRealtime) this.send({ type: "input_audio_buffer.clear" });
        else this.send({ realtimeInput: { audioStreamEnd: true } });
      }
      this.stream?.getAudioTracks().forEach((t) => (t.enabled = !on));
      this.emit();
      if (call === this) tellShell({ botId: this.bot.id, name: this.bot.name, since: this.t0 || this.since || Date.now(), muted: !!on });
    }

    async end(why) {
      if (this.closing) return;
      this.closing = true; this.live = false;
      try { this.stopClock?.(); } catch { /* none */ }
      try { this.stopChat?.(); } catch { /* none */ }
      removeEventListener("pagehide", this.onHide); document.removeEventListener("visibilitychange", this.onVisible);
      try { this.wake?.release(); } catch { /* none */ }
      const secs = this.t0 ? (Date.now() - this.t0) / 1000 : 0;
      try { this.ws?.close(); } catch { /* closed */ }
      this.stopSpeech();
      this.stream?.getTracks().forEach((t) => t.stop());
      try { this.out?.close(); this.inCtx?.close(); } catch { /* closed */ }
      await this.flush();
      let spent = null;
      try { const r = await MB.api("POST", "/api/voice/end", { callId: this.sess.callId, seconds: secs, promptTokens: this.prompt, responseTokens: this.resp }); spent = r; } catch { /* logged on the server as unfinished */ }
      this.over = { why: why || "", secs, cost: spent?.costUsd ?? null };
      this.set("over");
      this.emit();
      if (!this.quiet) tellShell(null);
    }
  }

  // ---------- Group chats and Huddles: the same live voice, one way at a time ----------
  // Listener: the microphone goes to Gemini Live, which only writes the words down (its one-word reply is never played).
  // It is a Call without a Bot, so the microphone, the clock, the limits and the day's cost all behave like a call.
  class Listener extends Call {
    constructor(onText, onFail) { super({ id: "", name: "", color: "" }, null); this.onText = onText; this.onFail = onFail; this.quiet = true; }
    message(m) {
      if (this.isRealtime) {
        if (m.type === "conversation.item.input_audio_transcription.delta" && m.delta != null) this.onInterim?.(m.delta);
        if (m.type === "conversation.item.input_audio_transcription.completed" && m.transcript) this.onText(m.transcript);
        if (m.type === "response.done") {
          const u = m.response?.usage;
          if (u) { this.prompt += u.input_tokens || 0; this.resp += u.output_tokens || 0; }
          this.stopSpeech();
        }
        return;
      }
      if (m.usageMetadata) { this.prompt += m.usageMetadata.promptTokenCount || 0; this.resp += m.usageMetadata.responseTokenCount || 0; }
      if (m.sessionResumptionUpdate?.newHandle) this.handle = m.sessionResumptionUpdate.newHandle;
      const sc = m.serverContent;
      if (sc?.interimInputTranscription?.text) this.onInterim?.(sc.interimInputTranscription.text);
      if (sc?.inputTranscription?.text) this.onText(sc.inputTranscription.text);
      if (sc && (sc.turnComplete || sc.interrupted)) this.stopSpeech();
    }
    play() { /* its one-word answer is never played */ }
    async tool(fc) { this.sendToolResult(fc, { error: "No tools here" }); }
    async flush() { /* nothing is written to a chat from here */ }
    async end(why) { const was = this.closing; await super.end(why); if (!was && why && this.onFail) this.onFail(why); }
  }
  // Starts the listener inside a tap. Resolves with it once the socket is ready; rejects with a plain reason.
  async function listen(onText, onFail) {
    const no = (m) => Object.assign(new Error(m), { noVoice: true }); // not set up here: the page may try the browser's own recognition
    if (!(await loadStatus())) throw no("Voice isn't available on this server.");
    const p = status.providers.find((x) => x.id === status.provider);
    if (!p?.key) throw no("Add your voice key first.");
    const l = new Listener(onText, onFail);
    try {
      l.prepare(); await l.mic();
      l.sess = await MB.api("POST", "/api/voice/session", { mode: "listen" });
      await l.open();
    } catch (e) {
      l.closing = true;
      try { l.stopClock?.(); removeEventListener("pagehide", l.onHide); document.removeEventListener("visibilitychange", l.onVisible); l.ws?.close(); } catch { /* fine */ }
      l.stream?.getTracks().forEach((t) => t.stop()); try { l.out?.close(); l.inCtx?.close(); } catch { /* fine */ }
      try { if (l.sess) await MB.api("POST", "/api/voice/end", { callId: l.sess.callId, seconds: 0 }); } catch { /* fine */ }
      throw new Error(plainError(e));
    }
    return l;
  }

  // Speaker: reads each Bot's words aloud in that Bot's own voice, one message after another. Each message opens as soon as it is queued,
  // so the next voice is ready when the last one stops. A message the voice could not read resolves false (the page then falls back).
  class Speaker {
    constructor() {
      const AC = window.AudioContext || window.webkitAudioContext;
      this.ctx = new AC({ sampleRate: 24000 }); this.ctx.resume?.();
      this.chain = Promise.resolve(); this.jobs = new Set(); this.next = 0; this.dead = false; this.opening = 0;
    }
    get busy() { return this.jobs.size > 0; }
    say(botId, text, h = {}) {
      const job = { botId, buf: [], ended: false, failed: false, srcs: new Set(), live: null, ws: null, sess: null, t0: Date.now(), h };
      this.jobs.add(job);
      // At most two sessions are open at once (the one playing and the next one ready), so a burst of messages cannot run into Google's limit.
      const opened = (async () => { while (this.opening >= 2 && !job.cancel && !this.dead) await new Promise((r) => setTimeout(r, 120)); this.opening++; job.counted = true; return this.open(job, text); })();
      const done = this.chain.then(() => this.play(job, opened)).catch(() => false).finally(() => { this.jobs.delete(job); if (job.counted) { job.counted = false; this.opening--; } });
      this.chain = done.then(() => {}, () => {});
      return done;
    }
    async open(job, text) {
      try {
        this.why = "";
        // No voice key saved: the server would answer 400 (and the browser logs it), so don't ask; the page reads with this device's voices.
        const st = status || await loadStatus(), pv = st && st.providers && st.providers.find((x) => x.id === st.provider);
        if (st && !(pv && pv.key)) { this.noKey = true; job.failed = false; this.finish(job); return false; }
        const sess = job.sess = await MB.api("POST", "/api/voice/session", { mode: "say", botId: job.botId }).catch((e) => { this.why = (e && e.message) || MB.t("the server said no"); report("say", 0, "session refused: " + this.why); throw e; });
        if (this.dead || job.cancel) { job.failed = false; this.finish(job); return false; }
        await new Promise((resolve, reject) => {
          const ws = job.ws = openVoiceWs(sess, false);
          let sentPrompt = false;
          const t = setTimeout(() => { this.why = this.why || MB.t("The voice service didn't answer in time"); report("say", 0, "no answer in 12s"); reject(new Error("no answer")); }, 12000);
          ws.onopen = () => ws.send(JSON.stringify(sess.protocol === "realtime" ? { type: "session.update", session: sess.setup } : { setup: sess.setup }));
          ws.onerror = () => { /* the close has the reason */ };
          ws.onclose = (ev) => { clearTimeout(t); job.ended = true; job.live?.(); if (!job.buf.length && !job.got) { job.failed = true; this.why = this.why || MB.t("Voice service closed the call"); report("say", ev && ev.code, ev && ev.reason); reject(new Error("closed")); } };
          ws.onmessage = async (ev) => {
            let m; try { m = JSON.parse(typeof ev.data === "string" ? ev.data : await ev.data.text()); } catch { return; }
            if (sess.protocol === "realtime") {
              if ((m.type === "session.created" || m.type === "session.updated") && !sentPrompt) {
                sentPrompt = true; clearTimeout(t); resolve();
                ws.send(JSON.stringify({ type: "conversation.item.create", item: { type: "message", role: "user", content: [{ type: "input_text", text: `Read this aloud: "${String(text).replace(/"/g, "'").slice(0, 1500)}"` }] } }));
                ws.send(JSON.stringify({ type: "response.create" }));
              }
              const delta = (m.type === "response.audio.delta" || m.type === "response.output_audio.delta") ? m.delta : "";
              if (delta) { job.got = true; job.audio = (job.audio || 0) + delta.length * 0.75 / 2 / 24000; job.buf.push(delta); job.live?.(); }
              if (m.type === "response.done") { job.ended = true; job.live?.(); try { ws.close(); } catch { /* gone */ } }
              return;
            }
            if (m.setupComplete) { clearTimeout(t); resolve(); ws.send(JSON.stringify({ realtimeInput: { text: `Read this aloud: "${String(text).replace(/"/g, "'").slice(0, 1500)}"` } })); }
            for (const p of m.serverContent?.modelTurn?.parts || []) if (p.inlineData?.data) { job.got = true; job.audio = (job.audio || 0) + p.inlineData.data.length * 0.75 / 2 / 24000; job.buf.push(p.inlineData.data); job.live?.(); }
            if (m.serverContent?.turnComplete) { job.ended = true; job.live?.(); try { ws.close(); } catch { /* gone */ } }
          };
        });
        return true;
      } catch { job.failed = !job.cancel; try { window.__vtWhy = this.why || "unknown"; } catch { /* none */ } this.finish(job); return job.cancel ? null : false; }
    }
    // The time reported is what was really spoken (plus a few seconds to connect), not the time the message waited in the queue.
    finish(job) { try { job.ws?.close(); } catch { /* gone */ } if (job.sess && !job.over) { job.over = true; MB.api("POST", "/api/voice/end", { callId: job.sess.callId, seconds: Math.min((Date.now() - job.t0) / 1000, (job.audio || 0) + 4) }).catch(() => {}); } }
    async play(job, opened) {
      const ok = await opened;
      if (this.dead || job.cancel) { this.finish(job); return null; } // cut off on purpose: nothing is read in its place
      if (!ok) { this.finish(job); return false; }
      let started = false;
      await new Promise((resolve) => {
        const pump = () => {
          while (job.buf.length) {
            const bytes = b64.dec(job.buf.shift()), n = bytes.length >> 1, pcm = new Int16Array(bytes.buffer, bytes.byteOffset, n);
            const buf = this.ctx.createBuffer(1, n, 24000), ch = buf.getChannelData(0); for (let i = 0; i < n; i++) ch[i] = pcm[i] / 32768;
            const s = this.ctx.createBufferSource(); s.buffer = buf; s.playbackRate.value = (status?.speed || 1); s.connect(this.ctx.destination);
            const at = Math.max(this.ctx.currentTime + 0.02, this.next); s.start(at); this.next = at + buf.duration / s.playbackRate.value;
            job.srcs.add(s); s.onended = () => job.srcs.delete(s);
            if (!started) { started = true; job.h.onstart?.(); }
          }
          if (this.dead || job.cancel) return resolve();
          if (job.ended && !job.buf.length) { const wait = Math.max(0, (this.next - this.ctx.currentTime) * 1000) + 120; setTimeout(resolve, wait); job.live = null; }
        };
        job.live = pump; pump();
        setTimeout(() => { job.ended = true; pump(); }, 90000);
      });
      this.finish(job);
      job.h.onend?.();
      return started;
    }
    // Cuts everything that is playing or queued.
    stop() {
      this.jobs.forEach((j) => { j.cancel = true; j.srcs.forEach((s) => { try { s.stop(); } catch { /* done */ } }); j.live?.(); this.finish(j); });
      this.next = 0;
    }
    close() { this.dead = true; this.stop(); try { this.ctx.close(); } catch { /* gone */ } }
  }

  function level(an) {
    if (!an) return 0;
    const d = new Uint8Array(an.fftSize); an.getByteTimeDomainData(d);
    let s = 0; for (let i = 0; i < d.length; i++) { const v = (d[i] - 128) / 128; s += v * v; }
    return Math.min(1, Math.sqrt(s / d.length) * 4);
  }

  // ---------- The call screen ----------
  // A record of what the provider sends and when, for finding caption delays in a real call. Off unless localStorage vbCapLog is "1"; read it with copy(JSON.stringify(__vbCap)).
  const CAPLOG = (() => { try { return localStorage.getItem("vbCapLog") === "1"; } catch { return false; } })();
  function capLog(c, m) {
    const sc = m.serverContent || {}, L = (window.__vbCap = window.__vbCap || []);
    L.push({ t: c.t0 ? Date.now() - c.t0 : 0, audio: (sc.modelTurn?.parts || []).filter((p) => p.inlineData).length, in: sc.inputTranscription?.text, inI: sc.interimInputTranscription?.text,
      out: sc.outputTranscription?.text, tc: sc.turnComplete || undefined, gc: sc.generationComplete || undefined, int: sc.interrupted || undefined,
      tool: m.toolCall ? 1 : undefined, keys: Object.keys(sc).join(","), lvlIn: +(c.lvlIn || 0).toFixed(2), state: c.state });
    if (L.length > 3000) L.shift();
  }

  let screen = null;

  const FACE = { connecting: "listening", reconnecting: "listening", listening: "listening", muted: "asleep", thinking: "thinking", working: "working", speaking: "idle", over: "idle" };
  const WORDS = { connecting: "Connecting…", reconnecting: "Reconnecting…", listening: "Listening…", muted: "Microphone off", thinking: "Thinking…", working: "Working on it…", speaking: "Speaking…", over: "Call ended" };
  // In Spanish the words of the call are translated here too: the small always-on-top window is another document, which the page translator never sees.
  const T = (x) => (window.MBI18N ? MBI18N.tr(x) : x);
  const TN = (x, name) => (window.MBI18N ? MBI18N.t(x, name) : x.replace("{0}", name));

  async function startCall(botId) {
    if (call && call.state !== "over") return;
    // One live voice at a time: a talk with a group (a Group chat or the VectoCode team chat) must end first.
    if (MB.voiceTalk?.active?.()) return MB.toast("You are talking to a group. End that first, then call.", { kind: "error", ms: 5000 });
    if (call) closeScreen();
    const bot = MB.bot(botId);
    if (!bot) return;
    const v2 = (await loadV2Status()) || v2Status;
    const eng = v2?.engine || "auto";
    if (eng === "local" && MB.voiceV2?.start) return MB.voiceV2.start(botId, { mode: "local" });
    if (eng === "v2" && MB.voiceV2?.start) return MB.voiceV2.start(botId, { mode: v2?.gcpReady ? "v2" : "local" });
    if (!(await loadStatus())) return MB.toast("Voice isn't available on this server.", { kind: "error" });
    const p = status.providers.find((x) => x.id === status.provider);
    if (!p?.key) {
      if (eng === "auto" && v2?.gcpReady && MB.voiceV2?.start) return MB.voiceV2.start(botId, { mode: "v2" });
      if ((eng === "auto" || eng === "realtime" || eng === "legacy") && MB.voiceV2?.start) return MB.voiceV2.start(botId, { mode: "local" });
      MB.toast("Add your voice key first, or switch to Free local voice."); return MB.openSettings("voice");
    }
    if (!navigator.mediaDevices?.getUserMedia) return MB.toast("This browser can't use the microphone here. Open the app over its secure address.", { kind: "error" });
    // Show the screen at once, so the tap answers right away.
    const c = new Call(bot, null);
    call = c;
    openScreen(c);
    c.since = Date.now();
    tellShell({ botId, name: bot.name, since: c.since, muted: false });
    try {
      // Sound starts inside the tap (phones insist), the token is asked for meanwhile.
      c.prepare();
      await c.mic();
      c.sess = await MB.api("POST", "/api/voice/session", { botId });
      c.speed = c.sess.speed || 1;
      await c.open();
    } catch (e) {
      const msg = plainError(e);
      if (e && e.name && !c.sess) report("start-" + e.name, 0, "");
      MB.toast(msg, { kind: "error", ms: 6000 });
      try { if (c.sess) await MB.api("POST", "/api/voice/end", { callId: c.sess.callId, seconds: 0 }); } catch { /* fine */ }
      c.closing = true; try { c.stopClock?.(); removeEventListener("pagehide", c.onHide); document.removeEventListener("visibilitychange", c.onVisible); c.wake?.release(); c.ws?.close(); } catch { /* fine */ }
      c.stream?.getTracks().forEach((t) => t.stop()); try { c.out?.close(); c.inCtx?.close(); } catch { /* fine */ }
      // The reason stays on the call screen until Close, so it can be read.
      c.over = { why: msg, secs: 0, cost: null, failed: true }; c.set("over"); c.emit(); tellShell(null);
    }
  }

  function openScreen(c) {
    hideDock(); hideTray();
    // One call mark: opening the layer closes the small window first.
    if (pip) { const p = pip; pip = null; try { p.unbind(); p.win.close(); } catch { /* already gone */ } }
    if (screen) { screen.el.remove(); screen = null; }
    const el = document.createElement("div");
    el.className = "vc"; el.setAttribute("role", "dialog"); el.setAttribute("aria-label", `Call with ${c.bot.name}`);
    el.innerHTML = `
      <header class="vc-top"><button type="button" class="icon-btn vc-back" data-vc="min" title="Back to the chat. The call stays on." aria-label="Back to the chat. The call stays on.">${CHEV}</button><span class="vc-meta"><span class="vc-live"><i></i><span data-vc="live">Live call</span></span><span class="vc-time" data-vc="time">0:00</span></span><span class="vc-tr"><button type="button" class="icon-btn" data-vc="out" title="Pop out into a small window" aria-label="Pop out into a small window" ${canPip() ? "" : "hidden"}>${POP}</button><button type="button" class="icon-btn" data-vc="gear" title="Voice and speed" aria-label="Voice and speed" aria-haspopup="dialog">${GEAR}</button></span></header>
      <div class="vc-stage"><div class="vc-id"><div class="vc-ring" data-vc="ring"><div class="vc-dots" aria-hidden="true">${Array.from({ length: 14 }, (_, i) => `<span style="--i:${i}"></span>`).join("")}</div><div class="vc-face" data-vc="face"></div></div>
        <h2 class="vc-name" data-vc="name">${esc(c.bot.name)}</h2><p class="vc-state" data-vc="state" aria-live="polite">Connecting</p>
        <div class="vc-work" data-vc="work" role="status" aria-live="polite" hidden></div>
        <button type="button" class="vc-need" data-vc="need" hidden></button></div>
        <div class="vc-team" data-vc="team" hidden></div>
        <div class="vc-cap" data-vc="cap" role="log" aria-label="What is being said" aria-live="off" tabindex="0"></div></div>
      <footer class="vc-bar">
        <button type="button" class="vc-btn" data-vc="mute" aria-pressed="false"><span class="vc-ico">${MIC}</span><span class="vc-lab">Mute</span></button>
        <button type="button" class="vc-btn on" data-vc="cc" aria-pressed="true" title="${T("Captions")}" aria-label="${T("Captions")}"><span class="vc-ico">${CC}</span><span class="vc-lab">Captions</span></button>
        <button type="button" class="vc-btn end" data-vc="hang"><span class="vc-ico">${HANG}</span><span class="vc-lab">Hang up</span></button>
      </footer><div class="vc-pop" data-vc="pop" hidden></div>`;
    document.body.appendChild(el);
    // The page behind stays still while the call layer is open.
    document.documentElement.classList.add("vc-lock");
    screen = { el, c, caps: true, lastFace: "", stick: true };
    const q = (k) => el.querySelector(`[data-vc="${k}"]`);
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-vc]"); if (!b) return;
      const k = b.dataset.vc;
      if (k === "hang") { if (c.state === "over") closeScreen(); else c.end(""); }
      else if (k === "mute") c.mute(!c.muted);
      else if (k === "cc") {
        screen.caps = !screen.caps; if (screen.caps && call) call.trayOff = false; b.classList.toggle("on", screen.caps); b.setAttribute("aria-pressed", String(screen.caps));
        const cn = T(screen.caps ? "Captions" : "Captions off"); b.title = cn; b.setAttribute("aria-label", cn); b.querySelector(".vc-ico").innerHTML = screen.caps ? CC : CCOFF;
        screen.capHtml = ""; screen.stick = true; paintCall();
      }
      else if (k === "need") { const id = c.bot.id; minimise(); try { MB.openBot(id); } catch { /* the chat is already there */ } }
      else if (k === "team-open") { const id = b.dataset.id; minimise(); try { MB.openBot(id); } catch { /* gone */ } }
      else if (k === "out") popOut(c);
      else if (k === "min") minimise();
      else if (k === "gear") togglePop();
      else if (k === "close") closeScreen();
    });
    q("cap").addEventListener("scroll", (e) => { const cp = e.target; screen.stick = cp.scrollHeight - cp.scrollTop - cp.clientHeight < 24; }, { passive: true });
    el.addEventListener("keydown", (e) => { if (e.key === "Escape") { if (!q("pop").hidden) togglePop(); else if (c.state === "over") closeScreen(); } });
    c.on(paintCall);
    paintCall();
    q("hang").focus({ preventScroll: true });
  }

  function togglePop() {
    const pop = screen.el.querySelector('[data-vc="pop"]');
    pop.hidden = !pop.hidden;
    if (!pop.hidden) {
      pickerInto(pop, { live: screen.c });
      const c = screen.c, mates = MB.bots().filter((b) => !b.hidden && b.id !== c.bot.id);
      if (mates.length) {
        const box = document.createElement("div"); box.className = "vc-hand";
        box.innerHTML = `<b>Put me through to</b><div>${mates.map((b) => `<button type="button" class="vt-b" data-hand="${esc(b.id)}">${MB.faceHtml(b, 30, "idle", { fixed: true, dot: false })}<span class="vt-t"><b>${esc(b.name)}</b></span></button>`).join("")}</div>`;
        box.addEventListener("click", (e) => { const h = e.target.closest("[data-hand]"); if (!h) return; const to = MB.bot(h.dataset.hand); pop.hidden = true; if (to) c.switchTo(to); });
        pop.appendChild(box);
      }
    }
  }

  // The words as rows: the owner's on the right, the Bot's on the left, the newest at the bottom. Used by the call layer and the small captions card.
  function captionRows(c, max = 8) {
    const turns = c.turns.filter((t) => t.text.trim()).slice(-max);
    const lastIdx = turns.length - 1;
    const heard = !c.muted && c.lastVoice && Date.now() - c.lastVoice < 1200 && !(lastIdx >= 0 && turns[lastIdx].role === "user" && !turns[lastIdx].done);
    const rows = turns.map((t, i) => {
      const mine = t.role === "user", live = !t.done && i === lastIdx;
      return `<p class="t ${mine ? "you" : "bot"}${live ? " live" : ""}${i < lastIdx - 1 ? " old" : ""}"><b>${mine ? "You" : esc(c.bot.name)}</b><span>${esc(cap1(tidy(t.text, mine)))}</span></p>`;
    });
    if (c.interim) rows.push(`<p class="t you live"><b>You</b><span>${esc(cap1(tidy(c.interim, true)))}</span></p>`);
    else if (heard) rows.push(`<p class="t you live hear"><b>You</b><span>…</span></p>`);
    if (!rows.length) rows.push(`<p class="t none"><span>Words show here as you talk.</span></p>`);
    return rows.join("");
  }

  function paintCall() {
    paintPip(); paintTray();
    if (!screen) { paintDock(); return; }
    const { el, c } = screen, q = (k) => el.querySelector(`[data-vc="${k}"]`);
    const st = c.state;
    el.dataset.state = st;
    if (screen.botId !== c.bot.id) { screen.botId = c.bot.id; screen.lastFace = ""; screen.workHtml = ""; q("name").textContent = c.bot.name; el.setAttribute("aria-label", `Call with ${c.bot.name}`); }
    q("ring").style.setProperty("--c", c.bot.color || "var(--text-2)");
    try { q("ring").dataset.temper = typeof temperOf === "function" ? temperOf(c.bot) : "steady"; } catch { /* steady */ }
    paintWork(c, q);
    const waited = c.pending > 0 && c.pendingAt ? Math.floor((Date.now() - c.pendingAt) / 1000) : 0;
    q("state").textContent = c.handing ? MB.t("Putting you through to {0}…", c.handing.name) : st === "working" ? (waited >= 8 ? `Still working on it… ${waited}s` : "Working on it…") : st === "over" && c.over?.failed ? "Call failed" : WORDS[st];
    const secs = c.t0 ? (Date.now() - c.t0) / 1000 : 0;
    q("time").textContent = st === "over" ? clock(c.over?.secs || 0) : clock(secs);
    q("live").textContent = st === "over" ? (c.over?.failed ? "Call failed" : "Call ended") : st === "connecting" ? "Connecting" : "Live call";
    let face = FACE[st] || "idle";
    // The Bot is busy in the background and nobody is speaking: its face shows it works (the ring and bob), whatever the voice does.
    if (screen.workOn && (face === "listening" || face === "idle") && st !== "speaking" && st !== "connecting" && !(c.lastVoice && Date.now() - c.lastVoice < 1200)) face = "working";
    el.classList.toggle("facework", face === "working");
    if (screen.lastFace !== face) {
      screen.lastFace = face;
      const T = innerWidth < 600 ? 128 : Math.max(104, Math.min(156, Math.round(innerHeight * 0.17)));
      q("face").innerHTML = MB.faceHtml(c.bot, T, face, { big: true, fixed: true, dot: false });
    }
    const lvl = st === "speaking" ? c.lvlOut : st === "listening" ? c.lvlIn : 0;
    q("ring").style.setProperty("--lvl", lvl.toFixed(2)); el.style.setProperty("--g", lvl.toFixed(2)); el.style.setProperty("--c", c.bot.color || "var(--text-2)");
    // A card that waits for a tap is one tap away: it never has to be spoken about.
    let waits = 0; try { waits = (MB.waiting?.ordered?.() || []).filter((i) => i.botId === c.bot.id).length; } catch { /* nothing waits */ }
    const need = q("need"); need.hidden = !waits || st === "over";
    if (waits) need.textContent = waits === 1 ? MB.t("1 card waiting") : MB.t("{0} cards waiting", waits);
    const mute = q("mute"); mute.classList.toggle("on", c.muted); mute.setAttribute("aria-pressed", String(c.muted));
    mute.querySelector(".vc-ico").innerHTML = c.muted ? MICOFF : MIC; mute.querySelector(".vc-lab").textContent = c.muted ? "Unmute" : "Mute";
    const last = c.turns[c.turns.length - 1];
    const cap = q("cap");
    if (st === "over") {
      cap.hidden = false; screen.capHtml = "";
      if (!screen.endFocus) { screen.endFocus = true; setTimeout(() => el.querySelector('[data-vc="close"]')?.focus({ preventScroll: true }), 0); }
      cap.innerHTML = c.over.failed ? `<p class="over" role="alert">${esc(c.over.why)}</p><p class="vc-sub">The call didn't start. Nothing was charged.</p><button type="button" class="mb-btn primary" data-vc="close">Close</button>` : `<p class="over">${esc(c.over.why || "The call is over.")}</p><p class="vc-sub">${clock(c.over.secs)}${c.over.cost != null ? ` · ${money(c.over.cost)}` : ""} · The words are in your chat.</p><button type="button" class="mb-btn primary" data-vc="close">Close</button>`;
    } else {
      cap.hidden = !screen.caps;
      el.classList.toggle("nocc", !screen.caps);
      const capHtml = captionRows(c);
      if (screen.capHtml !== capHtml) {
        screen.capHtml = capHtml; cap.innerHTML = capHtml;
        if (screen.stick) cap.scrollTop = cap.scrollHeight;
      }
    }
  }

  // The Bot's real work, as it happens: what it is doing now (the same plain line the rest of the app shows) and the steps it already finished.
  // Nothing here is made up: it reads the Bot's own working state. Other Bots that are working right now (for example one the call Bot asked
  // for help) show in a small row, one tap opens their chat. Empty and hidden when nobody is working.
  function paintWork(c, q) {
    const live = (() => { try { return MB.bot(c.bot.id) || c.bot; } catch { return c.bot; } })();
    const on = !!(live.working || c.pending > 0) && c.state !== "over";
    const now = on ? (live.status || "") : "";
    const tr = c.trail || (c.trail = []);
    if (on && now && (!tr.length || tr[tr.length - 1].t !== now)) tr.push({ t: now, at: Date.now() });
    if (tr.length > 5) tr.shift();
    const w = q("work"), idle = !on && tr.length && Date.now() - tr[tr.length - 1].at < 2200;
    if (!on && !idle) { tr.length = 0; }
    let html = "";
    if (on) {
      const done = tr.filter((x) => x.t !== now).slice(-2).map((x) => `<span class="w-done">${esc(x.t)}</span>`).join("");
      html = `<div class="w-now"><i class="w-spin" aria-hidden="true"></i><span>${esc(now || "Working on it")}</span></div>${done ? `<div class="w-trail">${done}</div>` : ""}`;
    } else if (c.handed && Date.now() - c.handed.at < 3500) {
      html = `<div class="w-now ok"><i class="w-tick" aria-hidden="true"></i><span>${esc(MB.t("{0} took over the call", c.bot.name))}</span></div>`;
    } else if (idle) {
      html = `<div class="w-now ok"><i class="w-tick" aria-hidden="true"></i><span>Done</span></div><div class="w-trail">${tr.slice(-2).map((x) => `<span class="w-done">${esc(x.t)}</span>`).join("")}</div>`;
    }
    if (screen.workHtml !== html) { screen.workHtml = html; w.innerHTML = html; }
    w.hidden = !html; screen.el.classList.toggle("has-work", !!html); screen.workOn = on;
    // Other Bots working right now.
    let others = [];
    try { others = MB.bots().filter((b) => b.id !== c.bot.id && !b.hidden && b.working).slice(0, 3); } catch { /* nobody else */ }
    const th = others.map((b) => `<button type="button" class="vt-b" data-vc="team-open" data-id="${esc(b.id)}" title="${esc(b.name)}">${MB.faceHtml(b, 34, "idle", { fixed: true, dot: false })}<span class="vt-t"><b>${esc(b.name)}</b><span>${esc(plainOf(b.status) || "Working")}</span></span></button>`).join("");
    const teamHtml = th ? `<span class="vt-lab">Also working</span>${th}` : "";
    const tm = q("team");
    if (screen.teamHtml !== teamHtml) { screen.teamHtml = teamHtml; tm.innerHTML = teamHtml; }
    tm.hidden = !teamHtml;
  }
  const plainOf = (s) => String(s || "").trim();

  // Spoken words, tidied for reading: no "uh", no doubled little words ("I I"). Only for the owner's own side; the Bot's words are shown as they came.
  const cap1 = (t) => t.replace(/^(\P{L}*)(\p{Ll})/u, (_, a, b) => a + b.toUpperCase());
  function tidy(text, mine) {
    let t = text.trim();
    if (mine) t = t.replace(/\b(uh|um|uhm|er|erm)\b[,.]?\s*/gi, "").replace(/\b(\w{1,3})(\s+\1\b)+/gi, "$1").replace(/\b(\w+\s+\w+)(\s+\1\b)+/gi, "$1").replace(/\s{2,}/g, " ").trim();
    return t;
  }

  // Hide the screen but keep the call going; the shell's strip or Return bar brings it back.
  function minimise() { const c = screen && screen.c; dismiss(); if (c && !c.closing && c.state !== "over") { showDock(c); showTray(c); } }

  // ---------- The words while the call is shrunk: a small captions card in the corner (opens from a labelled tab; the choice is remembered) ----------
  let tray = null;
  const lsGet = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
  const lsSet = (k, v) => { try { localStorage.setItem(k, v); } catch { /* not remembered */ } };
  function showTray(c) {
    hideTray();
    if (pip || c.trayOff) return;
    const el = document.createElement("div");
    el.className = "vc-tray"; el.setAttribute("role", "region"); el.setAttribute("aria-label", `Captions, call with ${c.bot.name}`);
    // The pill is a small icon (the word shows on hover or tap), it can be dragged to a free spot on either side, and the spot is remembered.
    el.innerHTML = `<button type="button" class="vc-tray-tab" data-t="tab" aria-expanded="false" title="${T("Captions")}" aria-label="${T("Captions")}">${CC}</button>
      <section class="vc-tray-card"><header><b>Captions</b><span class="vc-tray-acts"><button type="button" class="icon-btn" data-t="off" aria-label="${T("Turn captions off")}" title="${T("Turn captions off")}">${CCOFF}</button><button type="button" class="icon-btn" data-t="x" aria-label="Hide captions" title="Hide captions">${XIC}</button></span></header><div class="vc-tray-log" data-t="log" role="log" tabindex="0"></div></section>`;
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-t]"); if (!b || !tray) return;
      if (tray.dragged) { tray.dragged = false; return; } // the end of a drag is not a tap
      if (b.dataset.t === "off") { tray.c.trayOff = true; hideTray(); return; } // no captions pill for the rest of this call
      tray.open = b.dataset.t === "tab"; lsSet("vbTray", tray.open ? "1" : "0"); tray.html = ""; tray.stick = true; paintTray();
    });
    el.querySelector('[data-t="log"]').addEventListener("scroll", (e) => { const l = e.target; if (tray) tray.stick = l.scrollHeight - l.scrollTop - l.clientHeight < 24; }, { passive: true });
    document.body.appendChild(el);
    tray = { el, c, open: lsGet("vbTray") === "1", html: "", stick: true };
    placeTray(el);
    dragTray(el);
    paintTray();
  }
  // Where the pill sits: a side (l or r) and a height as a share of the screen. Kept inside the screen at any size.
  function placeTray(el) {
    let p = null; try { p = JSON.parse(lsGet("vbTrayPos") || "null"); } catch { /* default */ }
    if (!p || (p.side !== "l" && p.side !== "r") || !(p.y >= 0 && p.y <= 1)) { el.style.top = ""; return; }
    el.classList.toggle("left", p.side === "l");
    el.style.top = Math.min(Math.max(8, Math.round(p.y * innerHeight)), Math.max(8, innerHeight - 56)) + "px";
  }
  // Keeps the pill and the open card inside the screen: after the window or the keyboard changes size, and whenever the captions card grows.
  function fitTray() {
    if (!tray || tray.dragging) return; // not while a finger is moving it: the call repaints ten times a second and would put it back
    const el = tray.el;
    placeTray(el);
    const r = el.getBoundingClientRect(), room = (window.visualViewport ? window.visualViewport.height : innerHeight) - 8;
    if (r.bottom > room) el.style.top = Math.max(8, Math.round(r.top - (r.bottom - room))) + "px";
  }
  addEventListener("resize", fitTray);
  if (window.visualViewport) window.visualViewport.addEventListener("resize", fitTray);
  function dragTray(el) {
    const tab = el.querySelector('[data-t="tab"]');
    tab.addEventListener("pointerdown", (e) => {
      if (e.button) return;
      const sx = e.clientX, sy = e.clientY, top0 = el.getBoundingClientRect().top;
      let moved = false;
      const mv = (m) => {
        if (!moved && Math.hypot(m.clientX - sx, m.clientY - sy) < 8) return;
        moved = true; if (tray) tray.dragging = true; el.style.top = Math.min(Math.max(8, top0 + m.clientY - sy), Math.max(8, innerHeight - 56)) + "px";
        el.classList.toggle("left", m.clientX < innerWidth / 2);
      };
      const up = () => {
        removeEventListener("pointermove", mv); removeEventListener("pointerup", up); removeEventListener("pointercancel", up);
        if (tray) tray.dragging = false;
        if (!moved || !tray) return;
        tray.dragged = true; setTimeout(() => { if (tray) tray.dragged = false; }, 350);
        lsSet("vbTrayPos", JSON.stringify({ side: el.classList.contains("left") ? "l" : "r", y: el.getBoundingClientRect().top / innerHeight }));
      };
      addEventListener("pointermove", mv); addEventListener("pointerup", up); addEventListener("pointercancel", up);
    });
  }
  function hideTray() { if (tray) { tray.el.remove(); tray = null; } }
  function paintTray() {
    if (!tray) return;
    const { el, c } = tray;
    if (c.closing || c.state === "over") { hideTray(); return; }
    el.classList.toggle("open", tray.open);
    el.querySelector('[data-t="tab"]').setAttribute("aria-expanded", String(tray.open));
    if (!tray.open) { if (!tray.dragging) placeTray(el); return; }
    const log = el.querySelector('[data-t="log"]'), html = captionRows(c, 12);
    if (tray.html !== html) { tray.html = html; log.innerHTML = html; if (tray.stick) log.scrollTop = log.scrollHeight; }
    fitTray();
  }


  // ---------- The call in its own always-on-top window (Document Picture-in-Picture) ----------
  // Chrome and Edge 116+, Firefox 151+, Opera on a computer; not Safari or any phone. It needs a secure address and a tap or click to open.
  // The window is outside the page, so it never covers a button. Closing it never hangs up: the call layer comes back.
  let pip = null;
  function canPip() { return !!(window.documentPictureInPicture && window.isSecureContext !== false && matchMedia("(min-width: 900px)").matches); }
  async function popOut(c) {
    if (pip || !c || c.closing || !canPip()) return;
    let win;
    try { win = await window.documentPictureInPicture.requestWindow({ width: 360, height: 104 }); }
    catch (e) { MB.toast("This browser can't open the small window. The call keeps going here."); return; }
    for (const n of document.querySelectorAll('link[rel="stylesheet"], style')) win.document.head.appendChild(n.cloneNode(true));
    for (const a of ["data-theme", "data-motion", "data-text"]) { const v = document.documentElement.getAttribute(a); if (v != null) win.document.documentElement.setAttribute(a, v); }
    win.document.documentElement.className = document.documentElement.className;
    win.document.title = TN("Call with {0}", c.bot.name);
    win.document.body.className = "vc-pip-body";
    const root = win.document.createElement("div");
    root.className = "vc-pip"; root.setAttribute("role", "group"); root.setAttribute("aria-label", TN("Call with {0}", c.bot.name));
    root.innerHTML = `<span class="vc-dock-face" data-p="face"></span><span class="vc-dock-t"><b>${esc(c.bot.name)}</b><i data-p="line">${T("Live call")}</i></span><span class="vc-dock-lvl" aria-hidden="true"><u></u><u></u><u></u><u></u></span>
      <button type="button" class="vc-dock-b" data-p="mute" title="${T("Mute")}" aria-label="${T("Mute")}" aria-pressed="false">${MIC}</button>
      <button type="button" class="vc-dock-b end" data-p="hang" title="${T("Hang up")}" aria-label="${T("Hang up")}">${HANG}</button>`;
    win.document.body.appendChild(root);
    root.addEventListener("click", (e) => {
      const b = e.target.closest("[data-p]"); if (!b) return;
      if (b.dataset.p === "mute") c.mute(!c.muted);
      else if (b.dataset.p === "hang") { c.end(""); }
    });
    pip = { win, root, c, face: "", unbind: MB.bindCallLevel(root) };
    win.addEventListener("pagehide", () => {
      const p = pip; pip = null; if (p) p.unbind();
      // Closing the window (or its "back to tab" button) brings the call layer back; the call is never ended by it.
      if (call && !call.closing && !screen) openScreen(call);
    });
    dismiss(); hideDock();
    tellShell({ botId: c.bot.id, name: c.bot.name, since: c.since || c.t0 || Date.now(), muted: !!c.muted, popped: true });
    paintPip();
  }
  function paintPip() {
    if (!pip) return;
    const { root, c } = pip, q = (k) => root.querySelector(`[data-p="${k}"]`);
    if (c.closing || c.state === "over") {
      // The call ended while the page was out of sight: say what it cost in the page, then close the window.
      if (c.state === "over" && c.over && !pip.told) { pip.told = true; try { MB.toast(`${c.over.why || "The call is over."} ${clock(c.over.secs || 0)}${c.over.cost != null ? ` · ${money(c.over.cost)}` : ""} · The words are in your chat.`); } catch { /* no toast */ } }
      try { pip.win.close(); } catch { /* already gone */ }
      return;
    }
    const st = c.state;
    root.dataset.state = st; root.style.setProperty("--c", c.bot.color || "var(--text-2)");
    q("line").textContent = c.muted ? T("Muted") : st === "working" ? T("Working on it…") : st === "connecting" ? T("Connecting") : `${T(WORDS[st] || "Live call")} · ${clock(c.t0 ? (Date.now() - c.t0) / 1000 : 0)}`;
    const face = FACE[st] || "idle";
    if (pip.face !== face) { pip.face = face; q("face").innerHTML = MB.faceHtml(c.bot, 40, face, { fixed: true, dot: false }); }
    const m = q("mute"); m.classList.toggle("on", c.muted); m.setAttribute("aria-pressed", String(c.muted)); m.setAttribute("title", T(c.muted ? "Unmute microphone" : "Mute")); m.setAttribute("aria-label", T(c.muted ? "Unmute microphone" : "Mute")); m.innerHTML = c.muted ? MICOFF : MIC;
  }
  function bringBack() { try { pip?.win.close(); } catch { /* gone */ } }

  // ---------- The call as a layer over the whole app ----------
  // While the call is put away, a small dock floats above every screen: the Bot's face, the time, the voice level, Mute and Hang up.
  // It stays through any navigation; a tap on it brings the full call layer back.
  let dock = null;
  function showDock(c) {
    hideDock();
    if (pip) return; // the call is in its own window: that is the one call mark
    // With the shell present, its own call row takes room in the page (it never covers the working line, Stop or the text box): draw nothing here.
    if (typeof MB.setCall === "function") return;
    const d = document.createElement("div");
    d.className = "vc-dock"; d.setAttribute("role", "group"); d.setAttribute("aria-label", `Call with ${c.bot.name}`);
    d.innerHTML = `<button type="button" class="vc-dock-open" data-d="open" aria-label="Open the call with ${esc(c.bot.name)}"><span class="vc-dock-face" data-d="face"></span><span class="vc-dock-t"><b>${esc(c.bot.name)}</b><i data-d="line">Live call</i></span><span class="vc-dock-lvl" aria-hidden="true"><u></u><u></u><u></u><u></u></span></button>
      <button type="button" class="vc-dock-b" data-d="mute" aria-label="Mute" aria-pressed="false">${MIC}</button>
      <button type="button" class="vc-dock-b end" data-d="hang" aria-label="Hang up">${HANG}</button>`;
    d.addEventListener("click", (e) => {
      const b = e.target.closest("[data-d]"); if (!b) return;
      if (b.dataset.d === "open") { hideDock(); if (call && !call.closing && !screen) openScreen(call); }
      else if (b.dataset.d === "mute") c.mute(!c.muted);
      else if (b.dataset.d === "hang") { c.end(""); }
    });
    document.body.appendChild(d);
    dock = { el: d, c, face: "" };
    paintDock();
  }
  function hideDock() { if (dock) { dock.el.remove(); dock = null; } }
  function paintDock() {
    if (!dock) return;
    const { el, c } = dock;
    if (c.closing || c.state === "over") { hideDock(); return; }
    const q = (k) => el.querySelector(`[data-d="${k}"]`);
    const st = c.state;
    el.dataset.state = st;
    el.style.setProperty("--c", c.bot.color || "var(--text-2)");
    const lvl = st === "speaking" ? c.lvlOut : st === "listening" ? c.lvlIn : 0;
    el.style.setProperty("--lvl", lvl.toFixed(2));
    q("line").textContent = c.muted ? T("Muted") : st === "working" ? T("Working on it…") : st === "connecting" ? T("Connecting") : `${T(WORDS[st] || "Live call")} · ${clock(c.t0 ? (Date.now() - c.t0) / 1000 : 0)}`;
    const face = FACE[st] || "idle";
    if (dock.face !== face) { dock.face = face; q("face").innerHTML = MB.faceHtml(c.bot, 40, face, { fixed: true, dot: false }); }
    const m = q("mute"); m.classList.toggle("on", c.muted); m.setAttribute("aria-pressed", String(c.muted)); m.innerHTML = c.muted ? MICOFF : MIC;
  }
  // Leave with a short fade.
  function dismiss() { const s = screen; screen = null; document.documentElement.classList.remove("vc-lock"); if (!s) return; s.el.classList.add("out"); setTimeout(() => s.el.remove(), 200); }

  function closeScreen() {
    dismiss();
    if (call && !call.closing) call.end("");
    call = null; hideDock(); hideTray();
    tellShell(null);
  }

  // The laptop shell (when present) shows a live-call strip; it is told when a call starts and ends.
  function tellShell(info) { try { if (typeof MB.setCall === "function") MB.setCall(info); } catch { /* shell not there */ } }
  // Clicking the strip, menu row or Return bar asks for the call screen again.
  document.addEventListener("vb-call-open", () => { if (call && !call.closing && !screen) openScreen(call); });

  // ---------- Voice picker and speed: in the call, and in Settings ----------
  // Opens a one-line preview call: the provider says a short sentence in that voice.
  let previewing = null;
  // The line under the key row in Settings, Voice: what the last test or preview said, in plain words.
  function voiceNote(msg, bad) {
    const n = document.querySelector("[data-vs-msg]");
    if (n) { n.textContent = msg || ""; n.classList.toggle("bad", !!bad); n.hidden = !msg; }
    if (msg && bad) MB.toast(msg, { kind: "error", ms: 6000 });
  }
  // A heard voice sample is kept for this visit: hearing the same voice again costs nothing.
  const sampleCache = new Map();
  function playSample(chunks, btn) {
    const AC = window.AudioContext || window.webkitAudioContext;
    const ctx = new AC({ sampleRate: 24000 }); ctx.resume?.();
    let next = 0; const srcs = [];
    for (const data of chunks) {
      const bytes = b64.dec(data), n = bytes.length >> 1, pcm = new Int16Array(bytes.buffer, bytes.byteOffset, n);
      const buf = ctx.createBuffer(1, n, 24000), ch = buf.getChannelData(0); for (let i = 0; i < n; i++) ch[i] = pcm[i] / 32768;
      const s = ctx.createBufferSource(); s.buffer = buf; s.playbackRate.value = (status?.speed || 1); s.connect(ctx.destination);
      const at = Math.max(ctx.currentTime + 0.02, next); s.start(at); next = at + buf.duration / s.playbackRate.value; srcs.push(s);
    }
    btn.classList.add("playing");
    let closed = false;
    const stop = () => { if (closed) return; closed = true; srcs.forEach((x) => { try { x.stop(); } catch { /* done */ } }); try { ctx.close(); } catch { /* gone */ } btn.classList.remove("loading", "playing"); };
    previewing = { stop };
    setTimeout(stop, Math.max(0, (next - ctx.currentTime) * 1000 + 200));
  }
  async function preview(voiceId, btn) {
    if (previewing) { previewing.stop(); previewing = null; }
    if (sampleCache.has(voiceId)) return playSample(sampleCache.get(voiceId), btn);
    btn.classList.add("loading");
    const got = [];
    try {
      const v2 = await MB.api("GET", "/api/voice/v2/status").catch(() => null);
      if (v2?.effectiveEngine === "v2" && v2?.gcpReady) {
        const r = await MB.api("POST", "/api/voice/v2/preview", { voice: voiceId });
        btn.classList.remove("loading");
        voiceNote("");
        if (r?.audio) { sampleCache.set(voiceId, [r.audio]); return playSample([r.audio], btn); }
        return;
      }
      await loadStatus();
      const activeKey = status?.providers?.find((x) => x.id === status.provider)?.key;
      if (v2?.engine === "local" || !activeKey) {
        btn.classList.remove("loading");
        const ss = window.speechSynthesis, Utter = window.SpeechSynthesisUtterance;
        if (ss && Utter) {
          ss.cancel();
          const u = new Utter("Hi, I'm your Bot. This is how I sound.");
          u.rate = Math.max(0.75, Math.min(1.4, Number(status?.speed || 1)));
          u.onend = () => btn.classList.remove("playing");
          u.onerror = () => btn.classList.remove("playing");
          btn.classList.add("playing");
          previewing = { stop: () => { ss.cancel(); btn.classList.remove("playing"); } };
          ss.speak(u);
        } else {
          voiceNote("Free local voice works on calls in browsers that support speech.");
        }
        return;
      }
      const AC = window.AudioContext || window.webkitAudioContext;
      const ctx = new AC({ sampleRate: 24000 }); ctx.resume?.();
      const sess = await MB.api("POST", "/api/voice/session", { preview: true, voice: voiceId });
      const ws = openVoiceWs(sess, false);
      let next = 0, srcs = [], t0 = Date.now(), closed = false, sentPrompt = false;
      let heard = false;
      const stop = () => { if (closed) return; closed = true; srcs.forEach((s) => { try { s.stop(); } catch { /* done */ } }); try { ws.close(); } catch { /* gone */ } try { ctx.close(); } catch { /* gone */ } btn.classList.remove("loading", "playing"); MB.api("POST", "/api/voice/end", { callId: sess.callId, seconds: (Date.now() - t0) / 1000 }).catch(() => {}); };
      previewing = { stop };
      ws.onopen = () => ws.send(JSON.stringify(sess.protocol === "realtime" ? { type: "session.update", session: sess.setup } : { setup: sess.setup }));
      ws.onerror = () => { /* the close that follows has the reason */ };
      ws.onclose = (ev) => {
        if (!heard && !closed) { report("preview-closed", ev.code, ev.reason); voiceNote(closeReason(ev.code, ev.reason), true); }
        setTimeout(stop, Math.max(0, (next - ctx.currentTime) * 1000 + 200));
      };
      ws.onmessage = async (ev) => {
        const m = JSON.parse(typeof ev.data === "string" ? ev.data : await ev.data.text());
        const pushAudio = (b64Data) => {
          heard = true; voiceNote(""); got.push(b64Data);
          btn.classList.remove("loading"); btn.classList.add("playing");
          const bytes = b64.dec(b64Data), n = bytes.length >> 1, pcm = new Int16Array(bytes.buffer, bytes.byteOffset, n);
          const buf = ctx.createBuffer(1, n, 24000), ch = buf.getChannelData(0); for (let i = 0; i < n; i++) ch[i] = pcm[i] / 32768;
          const s = ctx.createBufferSource(); s.buffer = buf; s.playbackRate.value = (status?.speed || 1); s.connect(ctx.destination);
          const at = Math.max(ctx.currentTime + 0.02, next); s.start(at); next = at + buf.duration / s.playbackRate.value; srcs.push(s);
        };
        if (sess.protocol === "realtime") {
          if ((m.type === "session.created" || m.type === "session.updated") && !sentPrompt) {
            sentPrompt = true;
            ws.send(JSON.stringify({ type: "conversation.item.create", item: { type: "message", role: "user", content: [{ type: "input_text", text: `Say exactly this, warmly: "Hi, I'm your Bot. This is how I sound."` }] } }));
            ws.send(JSON.stringify({ type: "response.create" }));
          }
          const delta = (m.type === "response.audio.delta" || m.type === "response.output_audio.delta") ? m.delta : "";
          if (delta) pushAudio(delta);
          if (m.type === "response.done") { if (got.length) sampleCache.set(voiceId, got); ws.close(); }
          return;
        }
        if (m.setupComplete) ws.send(JSON.stringify({ realtimeInput: { text: `Say exactly this, warmly: "Hi, I'm your Bot. This is how I sound."` } }));
        for (const p of m.serverContent?.modelTurn?.parts || []) if (p.inlineData?.data) pushAudio(p.inlineData.data);
        if (m.serverContent?.turnComplete) { if (got.length) sampleCache.set(voiceId, got); ws.close(); }
      };
      setTimeout(() => { if (previewing && previewing.stop === stop) stop(); }, 20000);
    } catch (e) { btn.classList.remove("loading"); voiceNote(plainError(e), true); }
  }

  // A Bot's own voice, else the default voice.
  const voiceOf = (id) => (status?.botVoices && id && status.botVoices[id]) || status?.voice;

  // A small mark for the gender Google lists for a voice: the word shows on hover and is read aloud (text style, so phones do not turn it into a colour emoji).
  const gWord = (v) => (v.gender === "m" ? T("Male voice") : v.gender === "f" ? T("Female voice") : "");
  const gMark = (v) => (v.gender === "m" ? "\u2642\uFE0E" : v.gender === "f" ? "\u2640\uFE0E" : "");
  const gHtml = (v) => (gMark(v) ? `<span class="vp-g" title="${esc(gWord(v))}" aria-label="${esc(gWord(v))}">${gMark(v)}</span>` : "");

  function pickerInto(host, { live, botId, bare } = {}) {
    const s = status;
    const bid = botId || live?.bot?.id || "", cur = voiceOf(bid);
    host.innerHTML = `
      <div class="vp-head"><b>${bare ? "" : bid ? `Voice for ${esc(live?.bot?.name || MB.bots().find((b) => b.id === bid)?.name || "this Bot")}` : "Default voice"}</b><span>${esc(cur)}</span></div>
      <div class="vp-grid" role="radiogroup" aria-label="Voice">${s.voices.map((v) => `
        <div class="vp-v${v.id === cur ? " on" : ""}" role="radio" aria-checked="${v.id === cur}" tabindex="0" data-voice="${esc(v.id)}">
          <span class="vp-t"><b>${esc(v.id)}${gHtml(v)}</b><i>${esc(v.feel)}</i></span>
          <button type="button" class="vp-play" data-play="${esc(v.id)}" aria-label="Hear ${esc(v.id)}">${PLAY}</button></div>`).join("")}</div>
      <label class="vp-speed"><span>Speed</span><input type="range" min="0.8" max="1.25" step="0.05" value="${s.speed}" data-speed aria-label="Speed"><output>${Number(s.speed).toFixed(2).replace(/0$/, "")}x</output></label>
      `;
    const save = async (patch) => {
      try {
        if (patch.voice && bid) { await MB.api("PUT", "/api/voice/settings", { voice: patch.voice, botId: bid }); s.botVoices = { ...(s.botVoices || {}), [bid]: patch.voice }; }
        else { await MB.api("PUT", "/api/voice/settings", patch); Object.assign(s, patch); }
      } catch (e) { MB.toast(e.message, { kind: "error" }); }
    };
    host.onclick = (e) => {
      const play = e.target.closest("[data-play]");
      if (play) { e.stopPropagation(); return preview(play.dataset.play, play); }
      const v = e.target.closest("[data-voice]");
      if (v) { save({ voice: v.dataset.voice }).then(() => pickerInto(host, { live, botId, bare })); }
    };
    host.onkeydown = (e) => { const v = e.target.closest?.("[data-voice]"); if (v && (e.key === "Enter" || e.key === " ") && e.target === v) { e.preventDefault(); v.click(); } };
    const range = host.querySelector("[data-speed]"), out = host.querySelector("output");
    range.oninput = () => { const x = +range.value; out.textContent = `${x.toFixed(2).replace(/0$/, "")}x`; if (live) live.speed = x; };
    range.onchange = () => save({ speed: +range.value });
  }

  // Pick a Bot's voice without being in a call (nothing is spent until a sample is played, and a sample heard once is kept for this visit).
  async function pickDialog(botId) {
    const b = MB.bot(botId); if (!b) return;
    if (!(await loadStatus())) return MB.toast("Voice isn't available on this server.", { kind: "error" });
    const dlg = MB.dialog({ title: MB.t("Voice for {0}", b.name), body: `<div class="vs-picker" data-vs-picker></div>`, actions: [{ label: MB.t("Done"), kind: "primary" }] });
    pickerInto(dlg.querySelector("[data-vs-picker]"), { botId, bare: true });
  }

  // ---------- Settings: Voice ----------
  let v2Status = null;
  async function loadV2Status() {
    try { v2Status = await MB.api("GET", "/api/voice/v2/status"); } catch { v2Status = null; }
    return v2Status;
  }
  loadV2Status();
  async function renderSettings(el) {
    el.innerHTML = `<div class="mb-empty"><div class="s">Loading…</div></div>`;
    if (!(await loadStatus())) { el.innerHTML = `<div class="mb-empty"><div class="t">Voice isn't available</div><div class="s">This server doesn't have voice calls.</div></div>`; return; }
    const s = status;
    const v2 = (await loadV2Status()) || { engine: "auto", ready: true, localReady: true, gcpReady: false };
    const v2Eng = v2?.engine === "legacy" ? "realtime" : (v2?.engine || "auto");
    const hasRtKey = !!(s.providers || []).find((x) => x.id === s.provider)?.key;
    const effMode = v2Eng === "local" ? "local" : v2Eng === "v2" ? (v2?.gcpReady ? "v2" : "local") : (hasRtKey ? "realtime" : (v2Eng === "auto" && v2?.gcpReady ? "v2" : "local"));
    const effNote = effMode === "realtime"
      ? MB.t("Active now: {0}", s.providers.find((x) => x.id === s.provider)?.label || MB.t("Live voice"))
      : effMode === "v2"
        ? MB.t("Active now: {0}", "Google Cloud Chirp v2")
        : MB.t("Active now: {0}", v2?.localTtsMode === "piper" ? MB.t("Free local voice ($0, Piper)") : MB.t("Free local voice ($0)"));
    const br = await MB.api("GET", "/api/briefing").catch(() => ({ settings: { enabled: false, timeHhmm: "08:00", timezone: "America/Mexico_City", botId: "" }, latest: null }));
    const bSet = br?.settings || { enabled: false, timeHhmm: "08:00", timezone: "America/Mexico_City", botId: "" };
    const tzs = ["America/Mexico_City", "America/New_York", "America/Chicago", "America/Los_Angeles", "Europe/Madrid", "UTC"];
    if (bSet.timezone && !tzs.includes(bSet.timezone)) tzs.push(bSet.timezone);
    const botsNow = MB.bots().filter((b) => !b.hidden);
    const keyHint = (id) => (id === "openai" ? "Paste your OpenAI key" : id === "xai" ? "Paste your xAI key" : "Paste your Google AI key");
    const row = (p) => `
      <div class="mb-row srow vs-prov${p.ready ? "" : " off"}" data-prov="${esc(p.id)}">
        <label class="grow vs-pick"><input type="radio" name="vs-prov" value="${esc(p.id)}" ${p.id === s.provider ? "checked" : ""} ${p.ready ? "" : "disabled"}>
          <span><span class="s-t">${esc(p.label)}</span></span>${p.ready ? "" : `<span class="mb-chip">Soon</span>`}</label>
      </div>
      ${p.ready ? `<div class="mb-row srow"><div class="grow"><div class="s-t">${p.key ? "Key saved" : "Your key"}</div>${p.key ? `<div class="mb-sub">${p.key === "server" ? "Kept on the server." : "Kept encrypted on the server."}</div>` : ""}</div>
        <div class="s-acts">${p.key
          ? `<button type="button" class="mb-btn" data-vs="test" data-p="${esc(p.id)}">Test voice key</button>${p.key === "app" ? `<button type="button" class="mb-btn" data-vs="remove" data-p="${esc(p.id)}">Remove</button>` : ""}`
          : (s.keysInApp
            ? `<input type="password" class="mb-input" autocomplete="off" spellcheck="false" placeholder="${keyHint(p.id)}" data-vs-key="${esc(p.id)}" aria-label="${keyHint(p.id)}"><button type="button" class="mb-btn primary" data-vs="save" data-p="${esc(p.id)}">Save key</button>`
            : `<span class="mb-sub">Keys can't be added until the server has its encryption key.</span>`)}</div></div>` : ""}`;
    el.innerHTML = `
      <div class="d-card"><div class="mb-card-head">Voice engine</div>
        <div class="mb-row srow vs-prov"><label class="grow vs-pick"><input type="radio" name="vs-engine" value="auto" ${v2Eng === "auto" ? "checked" : ""}><span><span class="s-t">Auto (Best available)</span><span class="mb-sub">Uses your live voice key first, then Google Cloud voice, or free local voice ($0).</span></span></label></div>
        <div class="mb-row srow vs-prov"><label class="grow vs-pick"><input type="radio" name="vs-engine" value="realtime" ${v2Eng === "realtime" ? "checked" : ""}><span><span class="s-t">Live voice key (Instant duplex)</span><span class="mb-sub">Lowest latency with your Gemini, OpenAI, or xAI key.</span></span></label></div>
        <div class="mb-row srow vs-prov"><label class="grow vs-pick"><input type="radio" name="vs-engine" value="local" ${v2Eng === "local" ? "checked" : ""}><span><span class="s-t">Free local voice ($0)</span><span class="mb-sub">Runs with zero extra voice API cost out of the box.</span></span></label></div>
        <div class="mb-row srow vs-prov"><label class="grow vs-pick"><input type="radio" name="vs-engine" value="v2" ${v2Eng === "v2" ? "checked" : ""}><span><span class="s-t">Google Cloud Chirp v2</span><span class="mb-sub">Server-side streaming speech with Google Cloud credentials.</span></span></label></div>
        <div class="mb-row srow"><div class="grow"><div class="mb-sub" data-vs-eff>${esc(effNote)}</div></div></div>
        ${v2Eng === "v2" && !v2?.gcpReady ? `<div class="mb-row srow"><div class="grow"><div class="mb-sub">Google Cloud voice credentials are not set up on the server yet.</div></div></div>` : ""}</div>
      <div class="d-card"><div class="mb-card-head">Voice provider</div>
        ${s.providers.map(row).join("")}
        <div class="mb-row srow"><div class="grow"><div class="mb-sub vs-msg" data-vs-msg role="status" aria-live="polite" hidden></div><div class="mb-sub">About ${Math.max(1, Math.round(s.perMinuteUsd * 100))} cent${Math.round(s.perMinuteUsd * 100) > 1 ? "s" : ""} a minute.</div>${MB.learn("voice-calls")}</div></div></div>
      <div class="d-card" data-vs-briefing><div class="mb-card-head">Morning briefing</div>
        <div class="mb-row srow"><div class="grow"><div class="s-t">Enable daily briefing</div><div class="mb-sub">Builds a 90-second spoken executive summary each morning.</div></div>
          <div class="s-acts br-acts"><label class="vs-pick br-toggle"><input type="checkbox" data-vs-br="enabled" ${bSet.enabled ? "checked" : ""} aria-label="Enable daily briefing"></label></div></div>
        <div class="mb-row srow"><div class="grow"><div class="s-t">Briefing time</div><div class="mb-sub">24-hour time and timezone</div></div>
          <div class="s-acts br-acts"><input type="time" class="mb-input" data-vs-br="time" value="${esc(bSet.timeHhmm || "08:00")}" aria-label="Briefing time"><select class="mb-input" data-vs-br="tz" aria-label="Timezone">${tzs.map((z) => `<option value="${esc(z)}"${z === bSet.timezone ? " selected" : ""}>${esc(z)}</option>`).join("")}</select></div></div>
        <div class="mb-row srow"><div class="grow"><div class="s-t">Presenter Bot</div><div class="mb-sub" data-vs-br-note>${esc(br?.latest?.script ? MB.t("Latest script ready.") : MB.t("No briefing prepared yet."))}</div></div>
          <div class="s-acts br-acts">${botsNow.length ? `<select class="mb-input" data-vs-br="bot" aria-label="Presenter Bot">${botsNow.map((b) => `<option value="${esc(b.id)}"${b.id === bSet.botId ? " selected" : ""}>${esc(b.name)}</option>`).join("")}</select>` : ""}<button type="button" class="mb-btn primary" data-vs="briefing-play"${botsNow.length ? "" : " disabled"}>Play briefing</button><button type="button" class="mb-btn" data-vs="briefing-stop" hidden>Stop</button></div></div></div>
      <div class="d-card"><div class="mb-card-head">Each Bot's voice</div>
        ${MB.bots().filter((b) => !b.hidden).map((b) => `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(b.name)}</div></div>
          <div class="s-acts"><select class="mb-input" data-vs-bv="${esc(b.id)}" aria-label="Voice for ${esc(b.name)}">${s.voices.map((v) => `<option value="${esc(v.id)}"${v.id === voiceOf(b.id) ? " selected" : ""}>${esc(v.id)} ${gMark(v)} · ${esc(v.feel)}</option>`).join("")}</select></div></div>`).join("")}</div>
      <div class="d-card"><div class="mb-card-head">Microphone</div>
        <div class="mb-row srow"><div class="grow"><div class="s-t" data-vs-mic-now>System default</div><div class="mb-sub">Used on direct voice calls in this browser.</div></div>
          <div class="s-acts"><select class="mb-input" data-vs-mic aria-label="Microphone"></select><button type="button" class="mb-btn" data-vs="mics">Choose</button></div></div></div>
      <div class="d-card"><div class="mb-card-head">Default voice and speed</div><div class="vs-picker" data-vs-picker></div></div>
      <div class="d-card"><div class="mb-card-head">Limits</div>
        <div class="mb-row srow"><div class="grow"><div class="s-t">Live voice spending</div><div class="mb-sub">${s.limitMode === "none" ? MB.t("No limit. Used so far: {0}", money(s.spentInLimit)) : s.limitMode === "month" ? MB.t("{0} a month. Used this month: {1}", money(s.limitUsd), money(s.spentInLimit)) : MB.t("{0} in total. Used so far: {1}", money(s.limitUsd), money(s.spentInLimit))}</div></div></div>
        <div class="mb-row srow"><div class="grow"><div class="s-t">Longest call</div><div class="mb-sub">${s.maxMinutes < 1440 ? MB.t("Calls end after {0} min.", s.maxMinutes) : MB.t("No limit. A call runs until you hang up, up to about 19 hours.")}</div></div></div>
        <div class="mb-row srow"><div class="grow"><div class="mb-sub">${MB.t("Change these on the Limits page (Costs).")}</div></div></div></div>
      <div class="d-card"><div class="mb-card-head">Talking in groups</div>
        <div class="mb-row srow"><div class="grow"><div class="mb-sub">Chrome sends audio to Google.</div>${MB.learn("voice-typing")}</div></div></div>`;
    pickerInto(el.querySelector("[data-vs-picker]"), {});
    const micSel = el.querySelector("[data-vs-mic]"), micNow = el.querySelector("[data-vs-mic-now]"), micKey = "mb_voice_mic";
    const savedMic = () => { try { return localStorage.getItem(micKey) || ""; } catch { return ""; } };
    const fillMics = async () => {
      if (!micSel || !navigator.mediaDevices?.enumerateDevices) return;
      const devs = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === "audioinput");
      const cur = savedMic(), hasNames = devs.some((d) => d.label);
      micSel.innerHTML = `<option value="">${esc(MB.t("System default"))}</option>` + devs.filter((d) => d.deviceId).map((d, i) => `<option value="${esc(d.deviceId)}"${d.deviceId === cur ? " selected" : ""}>${esc(d.label || MB.t("Microphone {0}", i + 1))}</option>`).join("");
      if (micNow) micNow.textContent = micSel.options[micSel.selectedIndex]?.textContent || MB.t("System default");
      const btn = el.querySelector('[data-vs="mics"]'); if (btn) btn.hidden = hasNames;
    };
    void fillMics();
    const brPlay = el.querySelector('[data-vs="briefing-play"]'), brStop = el.querySelector('[data-vs="briefing-stop"]'), brNote = el.querySelector("[data-vs-br-note]");
    const onBrState = (ev) => {
      if (!el.isConnected) { document.removeEventListener("mb-briefing-state", onBrState); return; }
      const on = !!ev?.detail?.playing;
      if (brPlay) { brPlay.disabled = false; brPlay.textContent = MB.t(on ? "Playing…" : "Play briefing"); }
      if (brStop) brStop.hidden = !on;
    };
    document.addEventListener("mb-briefing-state", onBrState);
    const put = async (path, method, body) => { try { await MB.api(method, path, body); return true; } catch (e) { MB.toast(e.message, { kind: "error" }); return false; } };
    el.onclick = async (e) => {
      const b = e.target.closest("[data-vs]"); if (!b) return;
      if (b.dataset.vs === "mics") {
        try { (await navigator.mediaDevices.getUserMedia({ audio: true })).getTracks().forEach((t) => t.stop()); await fillMics(); }
        catch { MB.toast("Microphone access is blocked. Allow it in your browser settings.", { kind: "error" }); }
      } else if (b.dataset.vs === "save") {
        const input = el.querySelector(`[data-vs-key="${b.dataset.p}"]`);
        b.disabled = true; b.textContent = "Checking…";
        if (await put(`/api/voice/key/${b.dataset.p}`, "PUT", { key: input.value })) { input.value = ""; await Promise.all([loadStatus(), loadV2Status()]); MB.toast("Key saved."); renderSettings(el); } else { b.disabled = false; b.textContent = "Save key"; }
      } else if (b.dataset.vs === "test") {
        // Asks the active provider for one throw-away pass. No sound, no call, no cost.
        b.disabled = true; const was = b.textContent; b.textContent = "Testing…"; voiceNote("");
        try { await MB.api("POST", "/api/voice/test", { provider: b.dataset.p }); voiceNote("Voice key accepted and a one-use call pass was issued. Make a short call to finish the check."); }
        catch (err) { voiceNote(plainError(err), true); }
        b.disabled = false; b.textContent = was;
      } else if (b.dataset.vs === "remove") { if (await put(`/api/voice/key/${b.dataset.p}`, "DELETE")) { await Promise.all([loadStatus(), loadV2Status()]); renderSettings(el); } }
      else if (b.dataset.vs === "briefing-play" && MB.voiceV2?.playBriefing) {
        b.disabled = true; b.textContent = MB.t("Preparing…");
        try {
          const res = await MB.voiceV2.playBriefing(el.querySelector('[data-vs-br="bot"]')?.value || "");
          if (brNote && res?.briefing?.script) brNote.textContent = MB.t("Latest script ready.");
        } catch (err) {
          b.disabled = false; b.textContent = MB.t("Play briefing");
          MB.toast(plainError(err), { kind: "error" });
        }
      } else if (b.dataset.vs === "briefing-stop" && MB.voiceV2?.stopBriefing) {
        MB.voiceV2.stopBriefing();
      }
    };
    el.onchange = async (e) => {
      if (e.target.name === "vs-prov") { if (await put("/api/voice/settings", "PUT", { provider: e.target.value })) { await Promise.all([loadStatus(), loadV2Status()]); renderSettings(el); MB.toast("Saved."); } }
      else if (e.target.matches("[data-vs-mic]")) { try { localStorage.setItem(micKey, e.target.value); } catch {} if (micNow) micNow.textContent = e.target.options[e.target.selectedIndex]?.textContent || MB.t("System default"); MB.toast("Saved."); }
      else if (e.target.name === "vs-engine") { if (await put("/api/voice/v2/settings", "PUT", { engine: e.target.value })) { await loadV2Status(); renderSettings(el); MB.toast("Saved."); } }
      else if (e.target.matches("[data-vs-bv]")) { if (await put("/api/voice/settings", "PUT", { voice: e.target.value, botId: e.target.dataset.vsBv })) { s.botVoices = { ...(s.botVoices || {}), [e.target.dataset.vsBv]: e.target.value }; MB.toast("Saved."); } }
      else if (e.target.matches("[data-vs-br]")) {
        const body = {
          enabled: !!el.querySelector('[data-vs-br="enabled"]')?.checked,
          timeHhmm: el.querySelector('[data-vs-br="time"]')?.value || "08:00",
          timezone: el.querySelector('[data-vs-br="tz"]')?.value || "America/Mexico_City",
          botId: el.querySelector('[data-vs-br="bot"]')?.value || "",
        };
        if (await put("/api/briefing/settings", "PUT", body)) MB.toast("Saved.");
      }
      else if (e.target.matches("[data-vs-cap]")) { if (await put("/api/voice/settings", "PUT", { dailyCapUsd: +e.target.value })) MB.toast("Saved."); }
      else if (e.target.matches("[data-vs-max]")) { if (await put("/api/voice/settings", "PUT", { maxMinutes: +e.target.value })) MB.toast("Saved."); }
    };
  }

  MB.settingsTab({
    id: "voice", title: "Voice", order: 44, page: "voice", lead: "Talk to your Bots out loud.",
    words: "voice call phone speak talk microphone gemini live speed key limit",
    summary() {
      const eff = v2Status?.effectiveEngine || (v2Status?.engine === "local" ? "local" : v2Status?.engine === "v2" && v2Status?.gcpReady ? "v2" : null);
      if (eff === "local") return status?.voice ? `Free local voice, ${status.voice}` : "Free local voice";
      if (eff === "v2" && v2Status?.gcpReady) return status?.voice ? `Google Cloud Chirp v2, ${status.voice}` : "Google Cloud Chirp v2";
      if (status?.providers?.find((p) => p.id === status.provider)?.key) return `Ready, ${status.voice}`;
      if (v2Status?.localReady) return "Free local voice ready";
      return "Calls, voice and speed";
    },
    render: renderSettings,
  });

  // The call button in a Bot's chat.
  function wire() {
    const btn = document.getElementById("call-btn");
    if (!btn) return;
    btn.innerHTML = PHONE;
    btn.addEventListener("click", () => startCall(MB.activeBot()));
    // The button names whoever is open now, so it always says who it calls.
    const name = () => { const n = MB.bot(MB.activeBot())?.name; const t = n ? `Call ${n}` : "Call"; if (btn.title !== t) { btn.title = t; btn.setAttribute("aria-label", t); } };
    name(); for (const t of ["open", "bot", "resync"]) MB.on(t, name);
  }
  wire();
  loadStatus();
  MB.voice = { call: startCall, status: () => status, load: loadStatus, voiceOf, pickerInto, listen, speaker: () => new Speaker(), pickDialog };
  // Hooks for the shell's call row (the shell draws it; no DOM from here). The level is 0 to 1 while a call is live.
  const levelFns = new Set();
  MB.emitCallLevel = (v) => { const n = Math.max(0, Math.min(1, +v || 0)); levelFns.forEach((fn) => { try { fn(n); } catch {} }); };
  MB.onCallLevel = (fn) => { levelFns.add(fn); return () => levelFns.delete(fn); };
  MB.bindCallLevel = (el) => { const fn = (v) => el.style.setProperty("--lvl", v.toFixed(2)); levelFns.add(fn); return () => { levelFns.delete(fn); el.style.removeProperty("--lvl"); }; };
  MB.callMute = (on) => {
    if (MB.voiceV2?.active?.()) return MB.voiceV2.mute?.(on);
    if (call && !call.closing) call.mute(on === undefined ? !call.muted : !!on);
  };
  MB.callPopOut = () => { if (call && !call.closing) popOut(call); };
  MB.callPopped = () => !!pip;
  MB.callBringBack = bringBack;
  MB.callCanPopOut = () => canPip() && !MB.voiceV2?.active?.();
  MB.callEnd = () => {
    if (MB.voiceV2?.active?.()) return MB.voiceV2.stop();
    if (call && !call.closing) { if (call.state === "over") closeScreen(); else call.end(""); }
  };
})();
