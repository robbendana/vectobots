// MegaBots feature: GitHub for Code. Sign in with GitHub, pick a project (repo), tap Refresh to see newly allowed ones.
// The server holds every key and token; this page only shows names and sends taps.
(() => {
  const esc = (x) => MB.esc(x);
  const fail = (err) => (err && err.message) || "Something went wrong. Try again.";
  const MARK = '<svg class="i" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="currentColor" stroke="none"><path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12"/></svg>';
  const REFRESH = '<svg class="i" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.34-5.66M20 4v5h-5"/></svg>';
  const SEARCH = '<svg class="i" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4"/></svg>';
  const EYE = '<svg class="i" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.6 6.5-10 6.5S2 12 2 12z"/><circle cx="12" cy="12" r="2.8"/></svg>';

  let host = null, st = null, repos = [], projects = [], query = "", error = "", busy = false, picked = null, poll = 0, allOpen = false;
  const RECENT = 5;

  const ago = (iso) => {
    const t = Date.parse(iso);
    if (!t) return "";
    const d = Math.floor((Date.now() - t) / 86400000);
    if (d < 1) return "Updated today";
    if (d < 2) return "Yesterday";
    if (d < 14) return `${d} days ago`;
    if (d < 60) return `${Math.round(d / 7)} weeks ago`;
    if (d < 700) return `${Math.round(d / 30)} months ago`;
    return `${Math.round(d / 365)} years ago`;
  };

  async function load() {
    try {
      st = await MB.api("GET", "/api/github/status");
      if (st.state === "connected") {
        repos = (await MB.api("GET", "/api/github/repos")).repos.slice().sort((a, b) => String(b.pushed_at || "").localeCompare(String(a.pushed_at || "")));
        projects = (await MB.api("GET", "/api/code/projects")).projects;
      }
    } catch (err) { error = fail(err); }
    draw();
    clearTimeout(poll);
    if (projects.some((p) => p.status === "copying") && host && host.isConnected) poll = setTimeout(load, 1500);
  }

  async function act(fn, ok) {
    if (busy) return;
    busy = true; error = ""; draw();
    let failed = false;
    try { await fn(); if (ok) MB.toast(ok); } catch (err) { error = fail(err); failed = true; }
    busy = false;
    await load();
    if (failed) draw();
  }

  // Sends the browser to GitHub with the App's manifest, the way GitHub asks: a form post.
  function postToGitHub(action, manifest) {
    const f = document.createElement("form");
    f.method = "post"; f.action = action; f.style.display = "none";
    const i = document.createElement("input");
    i.type = "hidden"; i.name = "manifest"; i.value = manifest;
    f.appendChild(i); document.body.appendChild(f); f.submit();
  }

  function draw() {
    if (!host) return;
    const hadFocus = document.activeElement && document.activeElement.id === "gh-q";
    const moreFocus = document.activeElement && document.activeElement.dataset && document.activeElement.dataset.gh === "more";
    const err = error ? `<div class="gh-err" role="alert">${esc(error)}</div>` : "";
    if (!st) { host.innerHTML = `<div class="mb-empty">Loading…</div>`; return; }
    if (st.state === "locked") {
      host.innerHTML = `<div class="gh"><h2 class="gh-h">Connect GitHub</h2><div class="gh-empty"><b>Not ready yet</b><span class="mb-sub">${esc(st.why)}</span></div></div>`;
      return;
    }
    if (st.state !== "connected") {
      const first = st.state === "not_set_up";
      host.innerHTML = `<div class="gh"><h2 class="gh-h">Connect GitHub</h2><div class="mb-sub gh-lead">${MB.learn("github")}</div>${err}
        <div class="gh-btns"><button type="button" class="mb-btn primary" data-gh="${first ? "setup" : "signin"}" ${busy ? "disabled" : ""}>${MARK}Sign in with GitHub</button></div>
        </div>`;
      return;
    }
    const q = query.trim().toLowerCase();
    // Newest first. With no search only the latest few show, and one quiet button opens the rest in a box that scrolls.
    const open = (r) => projects.find((p) => p.repo === r.full_name);
    const found = repos.filter((r) => !q || r.full_name.toLowerCase().includes(q));
    const canFold = !q && repos.length > RECENT;
    // A repo with a started project (copying, failed, ready) stays in view, so a failed copy can always be retried or removed.
    const shown = canFold && !allOpen ? found.filter((r, i) => i < RECENT || open(r)) : found;
    const boxed = !!q || (canFold && allOpen);
    const rows = shown.map((r) => {
      const p = open(r), name = r.full_name.split("/")[1];
      const sub = p ? (p.status === "copying" ? "Getting it ready…" : p.status === "failed" ? `Could not copy: ${esc(p.error)}` : "Project ready") : `${r.private ? "Private" : "Public"} · ${esc(ago(r.pushed_at))}`;
      const act = !p ? `<button type="button" class="mb-btn sm" data-gh="pick" data-repo="${esc(r.full_name)}">Start</button>`
        : p.status === "failed" ? `<button type="button" class="mb-btn sm" data-gh="retry" data-id="${esc(p.id)}">Try again</button><button type="button" class="mb-btn ghost sm" data-gh="drop" data-id="${esc(p.id)}">Remove</button>` : "";
      return `<div class="mb-row gh-row"><span class="gh-mark">${MARK}</span><div class="grow gh-main"><div class="s-t">${esc(name)}</div><div class="mb-sub">${sub}</div></div>${act}</div>`;
    }).join("");
    const confirm = picked ? `<div class="d-card gh-confirm"><div class="gh-ct"><b>Start a project from ${esc(picked.split("/")[1])}?</b><span class="mb-sub">${MB.learn("github")}</span></div>
        <div class="gh-btns"><button type="button" class="mb-btn primary" data-gh="start">Start project</button><button type="button" class="mb-btn" data-gh="cancel">Cancel</button></div></div>` : "";
    const prevList = host.querySelector("#gh-list"), keepTop = prevList ? prevList.scrollTop : 0;
    host.innerHTML = `<div class="gh"><div class="gh-top"><div><h2 class="gh-h">Pick a project</h2><div class="mb-sub">${esc(st.login)} · ${MB.learn("github")}</div></div>
        <button type="button" class="mb-btn sm" data-gh="refresh" ${busy ? "disabled" : ""}>${REFRESH}Refresh</button></div>${err}${confirm}
      <label class="gh-search">${SEARCH}<input type="search" class="mb-input" id="gh-q" placeholder="Find a project" value="${esc(query)}" autocomplete="off" /></label>
      ${shown.length ? `<div class="d-card gh-list${boxed ? " gh-box" : ""}" id="gh-list"${boxed ? ' tabindex="0"' : ""}>${rows}</div>` : repos.length ? `<div class="mb-sub gh-none" role="status">No project by that name</div>` : `<div class="gh-empty"><b>No projects yet</b><span class="mb-sub">Choose projects on GitHub, then tap Refresh.</span></div>`}
      ${canFold ? `<button type="button" class="mb-btn ghost sm gh-more" data-gh="more" aria-expanded="${allOpen}" aria-controls="gh-list">${allOpen ? "Show fewer" : `Show all ${repos.length}`}</button>` : ""}
      <div class="mb-sub gh-fine">Not seeing a project? <a href="${esc(st.choose_more)}" target="_blank" rel="noopener">Choose more on GitHub</a>, then tap Refresh.</div>
      <div class="gh-foot"><button type="button" class="mb-btn ghost sm" data-gh="out">Sign out of GitHub</button></div></div>`;
    if (picked) { const c = host.querySelector(".gh-confirm"); if (c && c.scrollIntoView) c.scrollIntoView({ block: "nearest" }); }
    const input = host.querySelector("#gh-q");
    const nowList = host.querySelector("#gh-list");
    if (nowList && keepTop) nowList.scrollTop = keepTop;
    const more = host.querySelector("[data-gh=more]");
    if (more && moreFocus) more.focus();
    if (input && hadFocus) { input.focus(); const n = input.value.length; input.setSelectionRange(n, n); }
  }

  async function onClick(e) {
    const b = e.target.closest("[data-gh]");
    if (!b) return;
    const k = b.dataset.gh;
    if (k === "setup") return act(async () => { const r = await MB.api("POST", "/api/github/setup", { origin: location.origin }); postToGitHub(r.action, r.manifest); await new Promise(() => {}); });
    if (k === "signin") return act(async () => { const r = await MB.api("POST", "/api/github/sign-in", { origin: location.origin }); location.href = r.url; await new Promise(() => {}); });
    if (k === "refresh") return act(async () => { await MB.api("POST", "/api/github/refresh"); }, "Up to date");
    if (k === "pick") { picked = b.dataset.repo; return draw(); }
    if (k === "more") { allOpen = !allOpen; return draw(); }
    if (k === "cancel") { picked = null; return draw(); }
    if (k === "start") { const repo = picked; picked = null; return act(() => MB.api("POST", "/api/code/projects", { repo })); }
    if (k === "retry") return act(() => MB.api("POST", `/api/code/projects/${b.dataset.id}/retry`));
    if (k === "drop") return act(() => MB.api("DELETE", `/api/code/projects/${b.dataset.id}`), "Removed");
    if (k === "out") return act(() => MB.api("POST", "/api/github/disconnect"), "Signed out of GitHub");
  }

  // GitHub sends the browser back to /?github=connected or /?github=error&why=...: say so, and open this page.
  function landing() {
    const p = new URLSearchParams(location.search), g = p.get("github");
    if (!g) return;
    history.replaceState(null, "", location.pathname + location.hash);
    setTimeout(() => {
      MB.openSettings("github");
      if (g === "connected") MB.toast("GitHub is connected");
      else error = p.get("why") || "GitHub did not finish. Try again.";
    }, 600);
  }
  window.addEventListener("load", landing);
  // Back from GitHub with the Back button: the page comes from the cache with the button still switched off.
  window.addEventListener("pageshow", (e) => { if (e.persisted) { busy = false; draw(); } });

  MB.settingsTab({
    id: "github", title: "GitHub", order: 47, page: "accounts",
    words: "github code repo repository project sign in connect git",
    async summary() {
      try {
        const s = await MB.api("GET", "/api/github/status");
        if (s.state === "connected") return `${s.login} · ${s.repos} project${s.repos === 1 ? "" : "s"}`;
        if (s.state === "locked") return { text: "Needs the Vault key", needs: true };
        return "Sign in so Bots can work on your projects";
      } catch { return "Sign in so Bots can work on your projects"; }
    },
    render(el) {
      host = el; query = ""; allOpen = false; picked = null; st = null;
      el.onclick = onClick;
      el.oninput = (e) => { if (e.target.id === "gh-q") { query = e.target.value; draw(); } };
      draw(); load();
    },
  });
})();
