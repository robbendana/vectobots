// MegaBots feature: Settings > Computer > Updates. Shows the version that is ready, and installs it only after a tap and a confirm.
// The app only asks; the helper on the server does the install. State comes from GET /api/update.
(() => {
  const esc = (x) => MB.esc(x);
  // Words the app's tap answers use, mapped to the same sentence table as the helper's results (so they can be translated).
  const TAPS = { "That version is already running.": "already_running", "A different version is ready now. Look at it again before you install.": "newer_approved", "There is no earlier version to go back to.": "no_earlier", "That version is on the never-install list": "blocked" };
  const fail = (err) => { const k = TAPS[err && err.message]; return k && SAYS[k] ? SAYS[k]({}) : SAYS.tap_failed(); };
  let data = null;      // the last answer from the server
  let down = false;     // the server did not answer (it is restarting)
  let host = null;      // the section body on screen
  let timer = null;
  let asking = null;    // "install" or "undo" while its confirm is open
  let lastTitle = "";    // the name of the update seen on the card, kept for the busy title (the card goes once the new app runs)
  let note = "";        // an error line from the last tap

  // The server sends ids and numbers. Every sentence the person reads is written here, whole, so it can be translated.
  const SAYS = {
    installed: (d) => `Version ${shortOf(d.current || d.target)} is installed.`,
    rolled_back: () => "Something was wrong, so the app went back to the version you had. Nothing was lost.",
    rolled_back_data: () => "Something was wrong, so the app went back to the version you had, and your old data was put back from the backup. Data made since the install was kept in a separate folder.",
    build_failed: () => "The new version could not be built. Nothing was changed.",
    trial_failed: () => "The new version did not pass the trial on a copy of your data. Nothing was changed.",
    backup_failed: () => "The backup did not work, so nothing was installed.",
    swap_failed: () => "The new version could not be put in place, so the app went back to the version you had.",
    health_failed: () => "The new version did not start properly, so the app went back to the version you had.",
    no_connection: () => "Could not reach GitHub. Try again in a few minutes.",
    nothing_approved: () => "GitHub has no approved version yet.",
    blocked: () => "The approved version is on the never-install list, so it is not offered.",
    vault_missing: () => "The vault key was not found, so nothing was installed.",
    disk_space: () => "There is not enough free space on the server, so nothing was installed.",
    newer_approved: () => "A newer version was approved while this one was getting ready. Check again to see it.",
    restart_failed: () => "The backup did not work and the app could not start again. Tell your lead Bot.",
    rolled_back_voice: () => "Something was wrong, so the app went back to the version you had. The read-aloud voice could not be put back, so it needs to be set up again. Your data is safe.",
    already_running: () => "That version is already running, so nothing was changed.",
    voice_parts: () => "This version needs the read-aloud voice set up again on the server first. Nothing was changed.",
    unsafe_install: () => "The install on the server is not locked down, so nothing was installed.",
    too_many: () => "Too many updates today. Try again tomorrow.",
    unsigned_change: () => "The approved version has a change nobody signed off, so it was not installed.",
    not_set_up: () => "Installing updates from here isn't set up on this server yet.",
    no_earlier: () => "There is no earlier version to go back to.",
    undo_too_old: () => "The earlier version is too old to go back to.",
    undone: (d) => `The app went back to version ${shortOf(d.current)}.`,
    rollback_failed: () => "Going back did not work. Tell your lead Bot.",
    undo_failed: () => "Going back did not work. The app is as it was. Tell your lead Bot.",
    prepare_failed: () => "The new version could not be prepared, so nothing was changed.",
    bad_request: () => "The request was not understood. Try again.",
    tap_failed: () => "Something went wrong. Try again.",
    failed: () => "Something went wrong, and nothing was changed. Tell your lead Bot.",
  };
  const STEP = { download: "Getting the new version", build: "Building it", test: "Trying it on a copy of your data", backup: "Backing up your data", install: "Installing it", health: "Checking that it works" };
  const shortOf = (c) => (c && (c.short || String(c).slice(0, 7))) || "";
  const mins = (secs) => { const m = Math.max(1, Math.round(secs / 60)); return m === 1 ? "1 minute" : `${m} minutes`; };
  const prepLine = (d) => d.lastBuildSecs > 0 ? `Getting it ready takes about ${mins(d.lastBuildSecs)}. The app keeps working meanwhile.` : "Getting it ready takes several minutes. The app keeps working meanwhile.";
  const offLine = (d) => d.lastOffSecs > 0 ? `The app is off for about ${mins(d.lastOffSecs)} while it backs up and restarts.` : "The app is off for several minutes while it backs up and restarts.";
  const botsLine = (n) => n === 1 ? "1 Bot is working right now. Its task stops at the restart; ask it again after." : n > 1 ? `${n} Bots are working right now. Their tasks stop at the restart; ask them again after.` : "";
  const say = (d) => { const f = d.code && SAYS[d.code]; return f ? f(d) : d.message || ""; };
  const dayOf = (at) => { try { return at ? new Date(at * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" }) : ""; } catch { return ""; } };
  const backLabel = (d) => { const day = d.previous && dayOf(d.previous.at); return day ? `Go back to the version from ${day}` : "Go back to the earlier version"; };

  async function load() {
    try { data = await MB.api("GET", "/api/update"); down = false; } catch { down = true; }
    draw();
    clearTimeout(timer);
    // While it installs or the app restarts, look again every 2 seconds.
    if (host && host.isConnected && (down || (data && (data.state === "installing" || data.state === "checking")))) timer = setTimeout(load, 2000);
  }

  const list = (title, items) => items && items.length ? `<div class="up-list"><div class="up-list-t">${esc(title)}</div><ul>${items.map((i) => `<li>${esc(i)}</li>`).join("")}</ul></div>` : "";
  const row = (title, sub, acts) => `<div class="mb-row srow"><div class="grow"><div class="s-t">${title}</div>${sub ? `<div class="mb-sub">${sub}</div>` : ""}</div>${acts ? `<div class="s-acts">${acts}</div>` : ""}</div>`;
  const SAY = { done: ", done", doing: ", in progress", failed: ", did not work", skipped: ", skipped", todo: "" };
  const MARK = { done: "✓", doing: "•", failed: "!", skipped: "–", todo: "" };

  function stepsHtml(steps) {
    return `<ol class="up-steps">${(steps || []).map((s) => `<li class="up-step ${esc(s.state)}" data-step="${esc(s.id)}"><span class="up-mark" aria-hidden="true">${MARK[s.state] || ""}</span><span>${esc(STEP[s.id] || s.text)}</span><span class="up-sr">${esc(SAY[s.state] || "")}</span></li>`).join("")}</ol>`;
  }

  function confirmHtml(d) {
    if (asking === "install" && d.available) {
      const n = d.busyBots;
      const busy = botsLine(n) ? `<p>${esc(botsLine(n))}</p>` : "";
      return `<div class="st-confirm" role="alertdialog" aria-label="Install"><div class="st-confirm-text"><p>Install version ${esc(d.available.signed ? d.available.signed.short : d.available.short)}?</p><p>${esc(offLine(d))}</p><p>Your data is backed up first, and it goes back by itself if something is wrong.</p>${busy}</div>
        <div class="st-confirm-btns"><button class="mb-btn primary" data-up="yes">Install now</button><button class="mb-btn ghost" data-up="no">Cancel</button></div></div>`;
    }
    if (asking === "undo") {
      return `<div class="st-confirm" role="alertdialog" aria-label="Go back"><div class="st-confirm-text"><p>${esc(backLabel(d))}${d.previous ? ` (${esc(d.previous.short)})` : ""}?</p><p>${esc(offLine(d))}</p><p>Your data is kept as it is now.</p></div>
        <div class="st-confirm-btns"><button class="mb-btn primary" data-up="yes">Go back now</button><button class="mb-btn ghost" data-up="no">Cancel</button></div></div>`;
    }
    return "";
  }

  function body() {
    if (!data) return down ? `<div class="d-card">${row("The app is restarting...", "This page updates by itself.")}</div>` : `<div class="mb-empty"><div class="s">Loading...</div></div>`;
    const d = data;
    if (!d.enabled) return `<div class="d-card">${row("Installing updates from here isn't set up on this server yet.", "")}</div>`;
    const err = note ? `<div class="up-note bad" role="alert">${esc(note)}</div>` : "";
    const restarting = down ? `<div class="up-note" role="status">The app is restarting...</div>` : "";
    const busy = d.state === "installing" || d.state === "checking";
    let main = "";
    if (d.state === "installing") {
      if (d.available && d.available.title) lastTitle = d.available.title;
      const goingBack = d.steps && d.steps.length === 1 && d.steps[0].id === "install";
      const what = goingBack ? (dayOf(d.previous && d.previous.at) ? `Going back to the version from ${dayOf(d.previous.at)}` : "Going back to the earlier version") : (lastTitle ? `Installing: ${lastTitle}` : "Installing the new version");
      main = `<div class="d-card"><div class="mb-card-head">${esc(what)}</div><div class="up-pad">${stepsHtml(d.steps)}<p class="mb-sub up-keep">You can leave this page. ${esc(offLine(d))}</p></div></div>`;
    } else {
      if (say(d) && (d.state === "rolled_back" || d.state === "failed" || d.state === "done" || (d.state === "idle" && d.code))) {
        main += `<div class="d-card"><div class="up-pad"><div class="up-result ${esc(d.state)}" role="status">${esc(say(d))}</div>${d.state !== "done" && d.steps && d.steps.length ? stepsHtml(d.steps) : ""}</div></div>`;
      }
      if (d.available) {
        const a = d.available;
        const THIS_VERSION = ["rolled_back", "rolled_back_data", "rolled_back_voice", "build_failed", "trial_failed", "swap_failed", "health_failed"];
        const failedTry = (d.state === "rolled_back" || d.state === "failed") && d.target && d.target.commit === a.commit; // any failure of this version: "Try again", standard button
        const didNotWork = failedTry && THIS_VERSION.includes(d.code); // only when the version itself was the problem: the extra line
        // One dark (primary) button per view: it is the confirm's when a confirm is open, else Install.
        const instCls = asking || failedTry ? "mb-btn" : "mb-btn primary";
        main += `<div class="d-card"><div class="mb-card-head">A new version is ready</div><div class="up-pad">
          <div class="up-title">${esc(a.title)}</div><div class="mb-sub">${a.signed ? `Reviewed version ${esc(a.signed.short)}` : `Version ${esc(a.short)}`}</div>${a.signed ? `<details class="up-details"><summary>Details</summary><div class="mb-sub">Version ${esc(a.short)}</div></details>` : ""}${didNotWork ? `<div class="mb-sub">This is the version that did not work.</div>` : ""}
          ${list("What's in it", a.notes)}${list("What's not in it", a.notIncluded)}
          ${asking === "install" ? confirmHtml(d) : `<div class="up-prep mb-sub">${esc(prepLine(d))}</div><div class="up-act"><button class="${instCls}" data-up="install" ${busy ? "disabled" : ""}>${failedTry ? "Try again" : "Install"}</button></div>`}</div></div>`;
        main += `<div class="up-foot"><button class="mb-btn sm" data-up="check">Check again</button>${d.current ? `<span class="mb-sub">You have version ${esc(d.current.short)}</span>` : ""}</div>`;
      } else if (d.state !== "rolled_back" && d.state !== "failed") {
        main += `<div class="d-card">${row(d.checkedAt ? "You have the newest approved version" : "Not checked yet", d.current ? `Version ${esc(d.current.short)}` : "", `<button class="mb-btn sm" data-up="check" ${busy ? "disabled" : ""}>Check now</button>`)}</div>`;
      } else {
        main += `<div class="up-foot"><button class="mb-btn sm" data-up="check">Check again</button></div>`;
      }
      if (d.canUndo) main += `<div class="up-foot">${asking === "undo" ? confirmHtml(d) : `<button class="mb-btn sm" data-up="undo">${esc(backLabel(d))}</button>`}</div>`;
    }
    return restarting + err + main;
  }

  function draw() {
    if (!host || !host.isConnected) return;
    // Keep a focused button focused across the redraw.
    const f = document.activeElement && host.contains(document.activeElement) ? document.activeElement.dataset.up : null;
    host.innerHTML = `<div class="up">${body()}</div>`;
    if (f) host.querySelector(`[data-up="${f}"]`)?.focus();
  }

  async function post(path, payload) {
    note = "";
    try { data = await MB.api("POST", path, payload); down = false; } catch (e) { note = fail(e); }
    asking = null;
    draw();
    load();
  }

  MB.on("update", () => { if (host && host.isConnected) load(); });

  MB.settingsTab({
    id: "updates", title: "Updates", heading: "Updates", order: 95, page: "computer",
    words: "update updates install new version upgrade app newest restart go back",
    async summary() {
      try {
        const d = await MB.api("GET", "/api/update");
        if (!d.enabled) return "Not set up on this server";
        if (d.state === "installing") return { text: "Installing now", needs: true };
        if (d.available) return { text: `Update ready: version ${d.available.signed ? d.available.signed.short : d.available.short}`, needs: true };
        return d.current ? `Up to date: version ${d.current.short}` : "Up to date";
      } catch { return ""; }
    },
    render(el) {
      host = el; asking = null; note = "";
      el.onclick = (e) => {
        const b = e.target.closest("[data-up]");
        if (!b || b.disabled) return;
        const a = b.dataset.up;
        if (a === "install" || a === "undo") { asking = a; draw(); host.querySelector('[data-up="yes"]')?.focus(); }
        else if (a === "no") { asking = null; draw(); }
        else if (a === "check") { b.disabled = true; post("/api/update/check"); }
        else if (a === "yes") {
          b.disabled = true;
          if (asking === "install" && data && data.available) post("/api/update/install", { commit: data.available.commit });
          else if (asking === "undo") post("/api/update/undo");
        }
      };
      draw();
      load();
    },
  });
})();
