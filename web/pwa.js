// Installable app + live connection that heals itself. Loaded before app.js.
// - Registers the service worker (needed for "Install app" and the offline page).
// - MB_live(): an EventSource that reconnects after sleep, network changes and silent drops.
// - A signed-out answer (401) shows a "You were signed out" banner; nothing is lost, the page stays.
(() => {
  if ("serviceWorker" in navigator && isSecureContext) {
    addEventListener("load", () => navigator.serviceWorker.register("/sw.js").catch(() => {}));
  }

  // A page left open across an update would keep running the old files. When you come back to it, it asks the server which files are current and,
  // if they differ, reloads itself, but never in the middle of a call or a talk, or with words typed in a box.
  (() => {
    const tokens = (root) => [...root.querySelectorAll('script[src*="?v="],link[rel="stylesheet"][href*="?v="]')].map((e) => (e.getAttribute("src") || e.getAttribute("href")).split("?v=")[1]).sort().join(",");
    let first = "", last = 0;
    // The list is read once the whole page has loaded (this file runs before the others are on the page).
    addEventListener("load", () => { first = tokens(document); });
    const check = async () => {
      if (!first || document.visibilityState !== "visible" || Date.now() - last < 30000) return;
      last = Date.now();
      try {
        const r = await fetch("/", { cache: "no-cache", credentials: "same-origin" });
        if (!r.ok) return;
        const now = tokens(new DOMParser().parseFromString(await r.text(), "text/html"));
        if (!now || now === first) return;
        if (document.querySelector(".vc-live, [data-vt]") || [...document.querySelectorAll("textarea, input, [contenteditable=true]")].some((x) => String(x.value ?? x.textContent ?? "").trim() && x.type !== "hidden" && x.type !== "checkbox" && x.type !== "radio")) return;
        location.reload();
      } catch { /* offline: try next time */ }
    };
    document.addEventListener("visibilitychange", check);
    addEventListener("focus", check);
    addEventListener("pageshow", check);
  })();

  // Chrome offers its install prompt once; keep it for the "Install app" button in Settings.
  window.MB_install = { prompt: null, installed: matchMedia("(display-mode: standalone)").matches || navigator.standalone === true };
  addEventListener("beforeinstallprompt", (e) => { e.preventDefault(); MB_install.prompt = e; dispatchEvent(new Event("mb-install")); });
  addEventListener("appinstalled", () => { MB_install.prompt = null; MB_install.installed = true; dispatchEvent(new Event("mb-install")); });

  // Signed out: never leave the page by itself (that would lose the message being typed). Show one banner in its own row ABOVE the top bar: it takes
  // its own height and the app shrinks by that much (body.mb-has-out, --out-h), so nothing sits under it. "Sign in again" opens the sign-in page in a
  // new tab in a browser. In a home-screen app there are no tabs, so it signs in in the SAME window, after the unsent text is saved (the message box
  // saves itself per Bot in this browser; the app is told to flush it first). The banner goes away by itself when the sign-in is good.
  // Words are EN/ES (this file loads before the app's own strings).
  const T = {
    en: { msg: "You were signed out.", go: "Sign in again", keep: "Your unsent message is still here." },
    es: { msg: "Se cerró tu sesión.", go: "Iniciar sesión otra vez", keep: "Tu mensaje sin enviar sigue aquí." },
  };
  const lang = () => { let l = "en"; try { l = (window.MB && MB.lang) || document.documentElement.lang || navigator.language || "en"; } catch { /* keep en */ } return /^es/i.test(l) ? "es" : "en"; };
  const t = (k) => T[lang()][k] ?? T.en[k] ?? k;
  // Only say "still here" when there is something typed: the message box or any other text box on the page has words in it.
  // In a home-screen app the same window goes to the sign-in page, and only the one-Bot message box (#input) keeps its text across that (a draft per Bot in
  // browser storage); other text boxes (Group chat, Huddle) do not. So there the banner claims "still here" only for #input.
  const hasUnsent = () => standalone() ? !!document.getElementById("input")?.value.trim() : [...document.querySelectorAll("textarea, input, [contenteditable=true]")].some((x) => String(x.value ?? x.textContent ?? "").trim() && x.type !== "hidden" && x.type !== "checkbox" && x.type !== "radio");
  const standalone = () => { try { return matchMedia("(display-mode: standalone)").matches || navigator.standalone === true; } catch { return false; } };
  let bar = null, wait = null, watch = null;
  const hideBar = () => { if (bar) bar.remove(); bar = null; clearInterval(wait); wait = null; if (watch) watch.disconnect(); watch = null; document.body.classList.remove("mb-has-out"); document.documentElement.style.removeProperty("--out-h"); };
  const toSignIn = () => {
    if (bar) return;
    const here = location.pathname + location.search + location.hash;
    const st = document.createElement("style");
    st.textContent = ".mb-out{box-sizing:border-box;flex:none;display:flex;flex-wrap:wrap;align-items:center;gap:.25rem .75rem;padding:.5rem 1rem;background:var(--bg-3,#222220);color:var(--text,#edebe6);box-shadow:inset 0 -1px 0 var(--line-2,rgba(255,250,240,.12));font:600 .875rem/1.3 var(--font,inherit)}"
      + ".mb-out span{flex:1 1 12rem}.mb-out small{font-weight:400;color:var(--text-2,#b3b0a8)}"
      + ".mb-out a{text-decoration:none}"
      + "body.mb-has-out .app{height:calc(100dvh - var(--kb,0px) - var(--out-h,0px))}"
      // Other fixed layers must not cover the banner: the Details drawer (761 to 999 px) and the phone's About sheet start below it.
      + "@media (min-width:761px) and (max-width:999px){body.mb-has-out .details{top:calc(var(--gap,8px) + var(--out-h,0px))}}"
      + "@media (max-width:760px){body.mb-has-out .details{top:var(--out-h,0px)}}";
    bar = document.createElement("div");
    bar.className = "mb-out"; bar.setAttribute("role", "alert");
    bar.innerHTML = `<span></span><a class="mb-btn primary"></a>`;
    bar.firstChild.append(t("msg") + (hasUnsent() ? " " : ""));
    if (hasUnsent()) bar.firstChild.append(Object.assign(document.createElement("small"), { textContent: t("keep") }));
    const a = bar.lastChild;
    a.textContent = t("go");
    a.href = "/login?next=" + encodeURIComponent(here);
    if (standalone()) {
      a.addEventListener("click", (e) => {
        e.preventDefault();
        try { if (window.MB_flushDraft) MB_flushDraft(); } catch { /* the draft is saved on every keystroke anyway */ }
        location.assign(a.href);
      });
    } else { a.target = "_blank"; a.rel = "noopener"; }
    bar.append(st);
    // A normal row before the app: it pushes the page down. The app's height follows (--out-h is the row's height, kept in step if its words wrap).
    document.body.prepend(bar);
    document.body.classList.add("mb-has-out");
    const size = () => document.documentElement.style.setProperty("--out-h", bar.offsetHeight + "px");
    size();
    if (window.ResizeObserver) { watch = new ResizeObserver(size); watch.observe(bar); }
    wait = setInterval(recheck, 5000);
  };
  const recheck = () => signedIn(true).then((ok) => { if (ok === true) { hideBar(); dispatchEvent(new Event("online")); } });
  window.MB_signedOut = toSignIn;
  // Session expiry found early: look every 5 minutes and when the page comes back, so the banner shows before a send fails.
  setInterval(() => { if (!document.hidden && !bar) signedIn(true).then((ok) => { if (ok === false) toSignIn(); }); }, 300000);
  addEventListener("focus", () => { if (bar) recheck(); });

  // Is the sign-in still good? true / false, or null if the server can't be reached. The periodic and banner checks (light = true) ask
  // the tiny /api/session route (204, or 401 when signed out); the live-line check keeps asking /api/state, as before.
  const signedIn = (light) => fetch(light ? "/api/session" : "/api/state", { method: light ? "GET" : "HEAD", cache: "no-store" })
    .then((r) => r.status === 401 ? false : true).catch(() => null);

  // live(url, onMessage, onOpen): keeps one EventSource open for as long as the page lives. onOpen is called on EVERY open, the first
  // one too: the app starts its first load on the first call and resyncs on the later ones. (Called only on a reopen, the app's start
  // waited for its 3 s fallback timer on every open of the page, and the first real reconnect was taken for the first open.)
  // The server sends a "ping" every 15 s; no word for 40 s means the line is dead, so reopen.
  window.MB_live = (url, onMessage, onOpen) => {
    let es = null, last = Date.now(), retry = 1000, timer = null;
    const open = () => {
      clearTimeout(timer);
      if (es) es.close();
      es = new EventSource(url);
      last = Date.now();
      es.onopen = () => { last = Date.now(); retry = 1000; onOpen(); };
      es.onmessage = (ev) => { last = Date.now(); onMessage(ev); };
      es.addEventListener("ping", () => { last = Date.now(); });
      es.onerror = () => {
        if (es.readyState !== EventSource.CLOSED) return; // the browser is already retrying
        // Closed for good: maybe signed out, maybe the server is down. Find out, then retry.
        signedIn().then((ok) => {
          if (ok === false) { toSignIn(); return; }
          timer = setTimeout(open, retry);
          retry = Math.min(retry * 2, 30000);
        });
      };
    };
    const check = () => {
      if (document.hidden) return;
      if (!es || es.readyState === EventSource.CLOSED || Date.now() - last > 40000) open();
    };
    // Back from the background, the lock screen, or a network switch: check at once.
    addEventListener("visibilitychange", () => { if (!document.hidden) { if (Date.now() - last > 20000) open(); else check(); } });
    addEventListener("pageshow", (e) => { if (e.persisted) open(); });
    addEventListener("online", () => open());
    setInterval(check, 10000);
    open();
  };
})();
