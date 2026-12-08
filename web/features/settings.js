// MegaBots feature: Settings sections General (You), Computer, Logins (Connected accounts). Rows in cards; a change saves at once.
(() => {
  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      free: "Free",
      pro: "A Pro feature",
    },
    es: {
      free: "Gratis",
      pro: "Una función Pro",
    },
  };

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es" (same as features/accounts.js). Callers escape any vars they pass in. ----
  const lang = () => {
    let l = "";
    try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = (T[lang()][key] ?? T.en[key] ?? key);
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };
  const ZONES = [
    "America/Mexico_City", "America/New_York", "America/Chicago", "America/Denver", "America/Los_Angeles", "America/Bogota",
    "America/Sao_Paulo", "America/Argentina/Buenos_Aires", "America/Toronto", "Europe/London", "Europe/Madrid", "Europe/Paris",
    "Europe/Berlin", "Europe/Lisbon", "Africa/Cairo", "Asia/Dubai", "Asia/Kolkata", "Asia/Singapore", "Asia/Tokyo", "Australia/Sydney",
    "Pacific/Auckland", "UTC",
  ];
  const size = (b) => {
    if (b == null) return "unknown";
    if (b < 1024) return `${b} B`;
    const u = ["KB", "MB", "GB", "TB"];
    let n = b / 1024, i = 0;
    while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
    return `${n >= 100 ? Math.round(n) : n.toFixed(1)} ${u[i]}`;
  };
  const fail = (err) => (err && err.message) || "Something went wrong. Try again.";
  // An inline "are you sure" panel. Returns when the user picks; calls onYes if they confirm.
  function confirmBox(host, { text, yes, danger, onYes }) {
    host.innerHTML = `<div class="st-confirm" role="alertdialog"><div class="st-confirm-text">${text}</div>
      <div class="st-confirm-btns"><button class="mb-btn ${danger ? "danger" : "primary"}" data-yes>${esc(yes)}</button>
      <button class="mb-btn ghost" data-no>Cancel</button></div></div>`;
    host.querySelector("[data-no]").onclick = () => (host.innerHTML = "");
    host.querySelector("[data-yes]").onclick = async (e) => { e.target.disabled = true; await onYes(); };
    host.querySelector("[data-yes]").focus();
  }

  // ---------------------------------------------------------------- General
  const timeText = (hhmm) => {
    const [h, m] = String(hhmm).split(":").map(Number);
    return `${h % 12 || 12}${m ? `:${String(m).padStart(2, "0")}` : ""} ${h >= 12 ? "PM" : "AM"}`;
  };
  const city = (z) => z.split("/").pop().replace(/_/g, " ");
  const zoneLabel = (z) => (z.includes("/") ? `${city(z)} (${z.split("/")[0].replace(/_/g, " ")})` : z);
  MB.settingsTab({
    id: "general", title: "General", order: 10, page: "you",
    words: "name time zone timezone quiet hours night hold messages",
    async summary() {
      const s = await MB.api("GET", "/api/settings");
      const name = s.user_name || (MB.me() && MB.me().name) || "";
      return `${name ? `${name} · ` : ""}${city(s.timezone)} time · quiet ${timeText(s.quiet_start)} to ${timeText(s.quiet_end)}`;
    },
    async render(el) {
      el.innerHTML = loading();
      let s;
      try { s = await MB.api("GET", "/api/settings"); } catch (err) { el.innerHTML = problem(fail(err)); return; }
      const name = s.user_name || (MB.me() && MB.me().name) || "";
      const zones = ZONES.includes(s.timezone) ? ZONES : [s.timezone, ...ZONES];
      const row = (id, title, sub, control, more = "") => `<div class="mb-row srow"><label class="grow" for="${id}"><div class="s-t">${title}</div>${sub ? `<div class="mb-sub">${sub}</div>` : ""}${more}</label><div class="s-acts">${control}</div></div>`;
      const about = s.user_about || "";
      el.innerHTML = `<div class="d-card">
          <div class="mb-card-head">About you</div>
          <div class="mb-row srow pf-photo"><span class="pf-face" id="pf-face"></span><div class="grow"><div class="s-t">Your photo</div></div>
            <div class="s-acts"><input type="file" id="st-photo" accept="image/jpeg,image/png,image/webp" hidden /><button type="button" class="mb-btn" id="pf-pick">Upload photo</button><button type="button" class="mb-btn ghost" id="pf-del">Remove</button></div></div>
          ${row("st-name", "Your name", "", `<input class="mb-input s-in" id="st-name" maxlength="60" value="${esc(name)}" autocomplete="name" />`)}
          <div class="mb-row srow pf-about"><label class="grow" for="st-about"><div class="s-t">About me</div>${MB.learn("about-you")}</label>
            <textarea class="mb-input" id="st-about" rows="3" maxlength="500" placeholder="For example: coach and psychologist in Mexico City.">${esc(about)}</textarea></div>
          ${row("st-tz", "Time zone", "", `<select class="mb-input s-select" id="st-tz">${zones.map((z) => `<option value="${esc(z)}" ${z === s.timezone ? "selected" : ""}>${esc(zoneLabel(z))}</option>`).join("")}</select>`)}
        </div>
        <div class="d-card">
          <div class="mb-card-head">Quiet hours<span class="mb-sub">${MB.learn("quiet-hours")}</span></div>
          ${row("st-qs", "Quiet from", "", `<input class="mb-input s-in" id="st-qs" type="time" value="${esc(s.quiet_start)}" />`)}
          ${row("st-qe", "Quiet until", "", `<input class="mb-input s-in" id="st-qe" type="time" value="${esc(s.quiet_end)}" />`)}
        </div>
        ${window.MBI18N ? `<div class="d-card">${row("st-lang", "Language", "", `<select class="mb-input s-select" id="st-lang"><option value="auto" ${MBI18N.pref === "auto" ? "selected" : ""}>Automatic</option><option value="en" translate="no" ${MBI18N.pref === "en" || MBI18N.pref === "" ? "selected" : ""}>English</option><option value="es" translate="no" ${MBI18N.pref === "es" ? "selected" : ""}>Español (México)</option></select>`, MB.learn("language"))}</div>` : ""}
        <div class="d-card">${row("st-first", "First-time setup", "", `<button type="button" class="mb-btn" id="st-first">Run first-time setup again</button>`)}</div>`;
      el.querySelector("#st-first").onclick = () => MB.firstRun && MB.firstRun.open();
      // The photo: shrunk and centre-cropped to a 256 px square here, stored on the server, shown round everywhere.
      const paintFace = () => { el.querySelector("#pf-face").innerHTML = MB.meFace(72); el.querySelector("#pf-del").hidden = !MB.me().photo; };
      paintFace();
      const shrink = (file) => new Promise((ok, no) => {
        const url = URL.createObjectURL(file), img = new Image();
        img.onload = () => {
          const side = Math.min(img.naturalWidth, img.naturalHeight), c = document.createElement("canvas");
          c.width = c.height = 256;
          c.getContext("2d").drawImage(img, (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side, 0, 0, 256, 256);
          URL.revokeObjectURL(url);
          c.toBlob((b) => (b ? ok(b) : no(new Error("Could not read that picture."))), "image/jpeg", 0.88);
        };
        img.onerror = () => { URL.revokeObjectURL(url); no(new Error("Pick a JPG, PNG or WebP picture.")); };
        img.src = url;
      });
      el.querySelector("#pf-pick").onclick = () => el.querySelector("#st-photo").click();
      el.querySelector("#st-photo").onchange = async (e) => {
        e.stopPropagation();
        const f = e.target.files[0]; e.target.value = "";
        if (!f) return;
        try {
          const blob = await shrink(f);
          // The round preview shows at once, before the server has it.
          const pv = URL.createObjectURL(blob);
          el.querySelector("#pf-face").innerHTML = `<span class="you-face" style="width:72px;height:72px"><img src="${pv}" alt="" width="72" height="72" /></span>`;
          const r = await fetch("/api/profile/photo", { method: "PUT", body: blob, headers: { "Content-Type": "application/octet-stream" }, credentials: "same-origin" });
          if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || "Could not save the picture.");
          MB.setMe(await r.json()); paintFace(); MB.toast("Photo saved.");
        } catch (ex) { MB.toast(fail(ex), { kind: "error" }); }
      };
      el.querySelector("#pf-del").onclick = async () => {
        try { MB.setMe(await MB.api("DELETE", "/api/profile/photo")); paintFace(); MB.toast("Photo removed."); } catch (ex) { MB.toast(fail(ex), { kind: "error" }); }
      };
      // Each change saves at once. Something that can't be saved goes back to what it was.
      let saved = { user_name: name, user_about: about, timezone: s.timezone, quiet_start: s.quiet_start, quiet_end: s.quiet_end };
      el.onchange = async (e) => {
        if (e.target.id === "st-photo") return;
        if (e.target.id === "st-lang") { if (window.MBI18N) MBI18N.set(e.target.value); return; }
        const body = { user_name: el.querySelector("#st-name").value.trim(), user_about: el.querySelector("#st-about").value.trim(), timezone: el.querySelector("#st-tz").value, quiet_start: el.querySelector("#st-qs").value, quiet_end: el.querySelector("#st-qe").value };
        const put = (b) => { el.querySelector("#st-name").value = b.user_name; el.querySelector("#st-about").value = b.user_about; el.querySelector("#st-tz").value = b.timezone; el.querySelector("#st-qs").value = b.quiet_start; el.querySelector("#st-qe").value = b.quiet_end; };
        if (!body.user_name) { MB.toast("Enter your name.", { kind: "error" }); return put(saved); }
        if (!body.quiet_start || !body.quiet_end) { MB.toast("Pick a start and an end time for quiet hours.", { kind: "error" }); return put(saved); }
        try { await MB.api("PUT", "/api/general", body); saved = body; MB.setMe({ name: body.user_name, about: body.user_about }); MB.toast("Saved."); }
        catch (ex) { MB.toast(fail(ex), { kind: "error" }); put(saved); }
      };
    },
  });

  // ---------------------------------------------------------------- Motion (this device only)
  // Lively (the default) or Calm: one attribute on <html>, set before the first paint (index.html). Calm stops every loop except a working
  // Bot's face, turns entrances into a short fade and the finishing burst into a still check. With nothing stored it follows the system.
  const MOTIONS = [["lively", "Lively", "M3 14c2.5-6 4.5-6 6 0s3.5 6 6 0 3.5-6 6 0"], ["calm", "Calm", "M3 12h18"]];
  const sysCalm = matchMedia("(prefers-reduced-motion: reduce)");
  const storedMotion = () => { try { const m = localStorage.getItem("mb-motion"); return m === "lively" || m === "calm" ? m : null; } catch { return null; } };
  const motionNow = () => document.documentElement.getAttribute("data-motion") || "lively";
  const paintMotion = () => document.querySelectorAll("[data-motion-pick]").forEach((x) => { const on = x.dataset.motionPick === motionNow(); x.classList.toggle("on", on); x.setAttribute("aria-checked", on); });
  MB.setMotion = (v) => {
    if (!MOTIONS.some((x) => x[0] === v)) return;
    try { localStorage.setItem("mb-motion", v); } catch {}
    document.documentElement.setAttribute("data-motion", v);
    document.documentElement.classList.toggle("calm", v === "calm");
    paintMotion();
  };
  // The system setting changed while nothing is stored: follow it at once.
  sysCalm.addEventListener("change", () => {
    if (storedMotion()) return;
    document.documentElement.setAttribute("data-motion", sysCalm.matches ? "calm" : "lively");
    document.documentElement.classList.toggle("calm", sysCalm.matches);
    paintMotion();
  });

  // ---------------------------------------------------------------- Look: Light, Dark or the system's (this device only)
  // One attribute on <html>, set before the first paint (index.html). With nothing stored the page follows the system.
  const THEMES = [["system", "System", "M4 5h16v11H4zM9 20h6"], ["light", "Light", "M12 4v2M12 18v2M4 12h2M18 12h2M6.300 6.300l1.400 1.400M16.300 16.300l1.400 1.400M17.700 6.300l-1.400 1.400M7.700 16.300l-1.400 1.400M12 9a3 3 0 100 6 3 3 0 000-6z"], ["dark", "Dark", "M20 14.500A8 8 0 019.500 4 8 8 0 1020 14.500z"]];
  const storedTheme = () => { try { const t = localStorage.getItem("mb-theme"); return t === "light" || t === "dark" ? t : "system"; } catch { return "system"; } };
  const paintTheme = () => { const meta = document.querySelector('meta[name="theme-color"]'); const t = storedTheme();
    if (t === "system") document.documentElement.removeAttribute("data-theme"); else document.documentElement.setAttribute("data-theme", t);
    const dark = t === "dark" || (t === "system" && !matchMedia("(prefers-color-scheme: light)").matches);
    if (meta) meta.setAttribute("content", dark ? "#0b0b0a" : "#efede8");
    document.querySelectorAll("[data-theme-pick]").forEach((x) => { const on = x.dataset.themePick === t; x.classList.toggle("on", on); x.setAttribute("aria-checked", on); }); };
  MB.setTheme = (v) => {
    if (!THEMES.some((x) => x[0] === v)) return;
    try { if (v === "system") localStorage.removeItem("mb-theme"); else localStorage.setItem("mb-theme", v); } catch {}
    paintTheme();
  };
  matchMedia("(prefers-color-scheme: light)").addEventListener("change", paintTheme);

  // ---------------------------------------------------------------- Text size (this device only)
  const SIZES = [["mockup", "Normal"], ["large", "Large"], ["larger", "Larger"]];
  MB.setTextSize = (v) => {
    if (!SIZES.some((x) => x[0] === v)) return;
    try { localStorage.setItem("mb-text-size", v); } catch {}
    document.documentElement.setAttribute("data-text", v);
  };
  MB.settingsTab({
    id: "text-size", title: "Text size", order: 5, page: "you",
    words: "text size font bigger larger large small reading display motion animation calm lively reduce still movement look theme light dark mode night day appearance",
    summary() { const cur = document.documentElement.getAttribute("data-text") || "mockup"; return `Text size: ${(SIZES.find((x) => x[0] === cur) || SIZES[0])[1]}`; },
    render(el) {
      const cur = document.documentElement.getAttribute("data-text") || "mockup";
      el.innerHTML = `<div class="d-card"><div class="mb-row srow ts-row"><div class="grow"><div class="s-t" id="ts-label">Text size</div></div>
        <div class="ts-opts" role="radiogroup" aria-labelledby="ts-label">${SIZES.map(([id, label]) => `<button type="button" class="ts-opt ${id === cur ? "on" : ""}" role="radio" aria-checked="${id === cur}" data-text-size="${id}"><span class="ts-aa" aria-hidden="true">Aa</span><span class="ts-name">${esc(label)}</span></button>`).join("")}</div></div>
        <div class="mb-row srow ts-row"><div class="grow"><div class="s-t" id="th-label">Look</div></div>
        <div class="ts-opts" role="radiogroup" aria-labelledby="th-label">${THEMES.map(([id, label, d]) => `<button type="button" class="ts-opt mo-opt ${id === storedTheme() ? "on" : ""}" role="radio" aria-checked="${id === storedTheme()}" data-theme-pick="${id}"><svg class="mo-ic" viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg><span class="ts-name">${esc(label)}</span></button>`).join("")}</div></div>
        <div class="mb-row srow ts-row"><div class="grow"><div class="s-t" id="mo-label">Motion</div></div>
        <div class="ts-opts" role="radiogroup" aria-labelledby="mo-label">${MOTIONS.map(([id, label, d]) => `<button type="button" class="ts-opt mo-opt ${id === motionNow() ? "on" : ""}" role="radio" aria-checked="${id === motionNow()}" data-motion-pick="${id}"><svg class="mo-ic" viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg><span class="ts-name">${esc(label)}</span></button>`).join("")}</div></div></div>`;
      el.onclick = (e) => {
        const th = e.target.closest("[data-theme-pick]");
        if (th) return MB.setTheme(th.dataset.themePick);
        const m = e.target.closest("[data-motion-pick]");
        if (m) return MB.setMotion(m.dataset.motionPick);
        const b = e.target.closest("[data-text-size]");
        if (!b) return;
        MB.setTextSize(b.dataset.textSize);
        el.querySelectorAll("[data-text-size]").forEach((x) => { const on = x === b; x.classList.toggle("on", on); x.setAttribute("aria-checked", on); });
      };
    },
  });

  // ---------------------------------------------------------------- Computer
  const BOB = `<svg viewBox="0 0 24 24" width="36" height="36" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="6" width="16" height="12" rx="3"/><circle cx="9.500" cy="12" r="1"/><circle cx="14.500" cy="12" r="1"/></svg>`;
  const loading = () => `<div class="mb-empty"><div class="s">Loading...</div></div>`;
  const problem = (msg) => `<div class="mb-empty"><div class="t">That didn't load</div><div class="s">${esc(msg)}</div></div>`;
  function diskRow(d) {
    const pct = d.free_percent;
    const usedPct = pct == null ? 0 : Math.max(0, Math.min(100, 100 - pct));
    const lvl = usedPct > 95 ? "bad" : usedPct > 85 ? "warn" : "";
    return `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(d.label)}</div>
        <div class="mb-sub s-data">${pct == null ? "Free space unknown" : `${size(d.free_bytes)} free of ${size(d.total_bytes)}`} · this folder uses ${size(d.used_bytes)}</div></div>
      <span class="s-meter ${lvl}" role="img" aria-label="${pct == null ? "Disk size unknown" : `${Math.round(pct)}% free`}"><i style="width:${usedPct}%"></i></span>
      ${d.low ? `<span class="mb-chip bad">Low space</span>` : lvl === "warn" ? `<span class="mb-chip warn">Getting full</span>` : ""}</div>`;
  }
  function screensHtml(sc) {
    if (!sc.on) return `<div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">Screens are off on this server</div></div></div></div>`;
    if (!sc.bots.length) return `<div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">No Bots yet</div></div></div></div>`;
    return `<div class="d-card">${sc.bots.map((b) => `<div class="mb-row srow" data-bot="${esc(b.id)}">
      ${MB.bot(b.id) ? MB.avatarP(MB.bot(b.id), 28, { identity: true }) : ""}
      <div class="grow"><div class="s-t">${esc(b.name)}</div><div class="mb-sub">${b.status === "running" ? "Screen is on" : "Screen is off until the Bot needs it"}${b.working ? ", working now" : ""}</div>${MB.saas === true ? `<div class="mb-sub s-cost">${esc(t("pro"))}</div>` : ""}</div>
      <div class="s-acts"><span class="mb-chip ${b.status === "running" ? "ok" : ""}">${b.status === "running" ? "On" : "Off"}</span>
      <button class="mb-btn sm" data-restart="${esc(b.id)}" data-name="${esc(b.name)}">Restart screen</button></div></div>`).join("")}</div>`;
  }

  MB.settingsTab({
    id: "computer", title: "Computer", order: 40, page: "computer",
    words: "disk space storage clean up temp files screens restart",
    async summary() {
      const c = await MB.api("GET", "/api/computer");
      const d = c.disks.filter((x) => x.free_percent != null).sort((a, b) => a.free_percent - b.free_percent)[0];
      if (!d) return "Free space unknown";
      return { text: `${size(d.free_bytes)} free of ${size(d.total_bytes)}${d.low ? ". Space is low" : ""}`, needs: !!d.low };
    },
    async render(el) {
      el.innerHTML = loading();
      let c;
      try { c = await MB.api("GET", "/api/computer"); } catch (err) { el.innerHTML = problem(fail(err)); return; }
      const low = c.disks.find((d) => d.low);
      el.innerHTML = `${low ? `<div class="st-warn" role="alert">Disk space is low on ${esc(low.label)}: under ${c.low_percent}% free. Clean up temp files below.</div>` : ""}
        <div class="d-card">
          ${c.disks.map(diskRow).join("")}
          <div class="mb-row srow"><div class="grow"><div class="s-t">Temp files</div><div class="mb-sub">Deletes temp and Downloads files over 7 days.</div>${MB.learn("temp-files")}${MB.saas === true ? `<div class="mb-sub s-cost">${esc(t("free"))}</div>` : ""}</div>
            <div class="s-acts"><button class="mb-btn sm" id="st-clean">Clean up</button></div></div>
          <div id="st-clean-box" class="st-box"></div>
        </div>
        <h3 class="mb-section-title">The Bots' screens</h3>
        <div id="st-screens">${screensHtml(c.screens)}</div>
        <div id="st-screen-box"></div>`;
      const box = el.querySelector("#st-clean-box");
      el.querySelector("#st-clean").onclick = async (e) => {
        const b = e.currentTarget; b.disabled = true; box.innerHTML = `<p class="mb-sub">Checking...</p>`;
        try {
          const dry = await MB.api("POST", "/api/computer/cleanup", { dry_run: true });
          b.disabled = false;
          if (!dry.count) { box.innerHTML = `<p class="mb-sub">Nothing to clean up. No files older than 7 days.</p>${refusedHtml(dry.refused)}`; return; }
          confirmBox(box, {
            text: MB.t(dry.count === 1 ? "Delete {0} old file and free about {1}? This can't be undone." : "Delete {0} old files and free about {1}? This can't be undone.", `<strong>${dry.count}</strong>`, `<strong>${size(dry.freed_bytes)}</strong>`),
            yes: "Delete files", danger: true,
            onYes: async () => {
              try {
                const r = await MB.api("POST", "/api/computer/cleanup", {});
                box.innerHTML = `<div class="st-result"><strong>Removed ${r.count} file${r.count === 1 ? "" : "s"}, freed ${size(r.freed_bytes)}.</strong>
                  <ul class="st-files">${r.removed.map((f) => `<li>${esc(f.path)} <span class="mb-sub">${size(f.bytes)}</span></li>`).join("")}</ul>
                  ${r.count > r.removed.length ? `<p class="mb-sub">And ${r.count - r.removed.length} more.</p>` : ""}${refusedHtml(r.refused)}</div>`;
                MB.toast(`Freed ${size(r.freed_bytes)}`);
              } catch (err) { box.innerHTML = `<p class="st-error">${esc(fail(err))}</p>`; }
            },
          });
        } catch (err) { b.disabled = false; box.innerHTML = `<p class="st-error">${esc(fail(err))}</p>`; }
      };
      const sbox = el.querySelector("#st-screen-box");
      el.querySelector("#st-screens").onclick = (e) => {
        const b = e.target.closest("[data-restart]");
        if (!b) return;
        confirmBox(sbox, {
          text: `Restart ${esc(b.dataset.name)}'s screen? Anything open on it, like a browser page, will close.`, yes: "Restart screen", danger: false,
          onYes: async () => {
            try {
              const sc = await MB.api("POST", `/api/computer/screens/${encodeURIComponent(b.dataset.restart)}/restart`, {});
              el.querySelector("#st-screens").innerHTML = screensHtml(sc);
              sbox.innerHTML = ""; MB.toast("Screen restarted");
            } catch (err) { sbox.innerHTML = `<p class="st-error">${esc(fail(err))}</p>`; }
          },
        });
      };
    },
  });
  // ---------------------------------------------------------------- Search finds single settings
  // One line per setting row: the section it sits in, its title as the page prints it, and the plain words people use for it.
  // The search box lists these (hidden until you type) and opens the page with the row lit. A check opens each one, so a
  // renamed row cannot slip out of search.
  const ROWS = [
    ["text-size", "Text size", "bigger larger font small reading letters size"],
    ["text-size", "Look", "dark light theme night mode day appearance colours"],
    ["text-size", "Motion", "animation calm lively reduce still movement"],
    ["general", "Your photo", "picture avatar face profile upload"],
    ["general", "Your name", "call me profile"],
    ["general", "About me", "bio profile who i am"],
    ["general", "Time zone", "timezone clock city country hours"],
    ["general", "Quiet from", "quiet hours night mute silence do not disturb hold messages sleep"],
    ["general", "Quiet until", "quiet hours morning mute silence do not disturb hold messages sleep"],
    ["general", "First-time setup", "start again setup questions onboarding restart"],
    ["device", "App", "install home screen phone pwa"],
    ["device", "Signed in", "sign out log out logout session password"],
    ["notifications", "Show notifications", "alerts pings browser permission allow block"],
    ["notifications", "Play a sound when a Bot needs you", "sound beep chime noise quiet audio"],
    ["notifications", "Pings when the app is closed", "push background phone alerts"],
    ["notifications", "Language", "voice typing dictation microphone speech spanish english"],
    ["computer", "Temp files", "clean up delete disk space storage free memory full"],
    ["computer", "The Bots' screens", "screen browser desktop restart display"],
    ["laptop", "Pairing", "pair code connect helper link"],
    ["usage", "Monthly limit", "limit budget cap spending money dollars cost stop"],
    ["usage", "At the limit", "limit warning 80% 95% budget spending notice"],
  ];
  MB.settingsRows = () => ROWS.map(([tab, label, words]) => ({ tab, label, words }));
  // Opens the page that holds a row and lights the row. The page may draw late (it asks the server), so look for a while.
  const norm = (x) => String(x || "").replace(/\?$/, "").replace(/\s+/g, " ").trim().toLowerCase();
  let lookGen = 0;
  MB.openSettingsRow = (tab, label) => {
    MB.openSettings(tab);
    const want = norm(label), wantEs = norm(MB.t(label)), t0 = Date.now(), mine = ++lookGen; // a newer search ends this one
    let scrolled = false;
    // The page draws again once its answers arrive and that wipes the mark, so the mark is put back until a few seconds have passed.
    const look = () => {
      if (mine !== lookGen) return;
      const age = Date.now() - t0;
      const hit = [...document.querySelectorAll("#view .s-t, #view .mb-card-head, #view .mb-section-title")].find((n) => [want, wantEs].includes(norm(n.firstChild?.textContent ?? n.textContent)) || [want, wantEs].includes(norm(n.textContent)));
      const row = hit && (hit.closest(".mb-row") || hit.closest(".d-card") || hit);
      if (row && !row.classList.contains("st-found")) {
        document.querySelectorAll(".st-found").forEach((x) => x.classList.remove("st-found"));
        row.classList.add("st-found");
        if (!scrolled) { scrolled = true; row.scrollIntoView({ block: "center" }); }
      }
      if (age < 3500) setTimeout(look, 150);
      else document.querySelectorAll(".st-found").forEach((x) => x.classList.remove("st-found"));
    };
    setTimeout(look, 120);
  };
  function refusedHtml(r) {
    return r && r.length ? `<p class="mb-sub">Skipped ${r.length} link${r.length === 1 ? "" : "s"} that point outside the workspace.</p>` : "";
  }
})();
