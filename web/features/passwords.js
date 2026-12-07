// VectoBots feature: the Vault, a small password manager in its own window (separate from Apps).
// List, search, add, edit, delete, show and copy behind the app password, CSV import and export.
// Passwords never sit in the page: they are fetched on a Show or Copy, held for a few seconds, and dropped.
(() => {
  const esc = (x) => MB.esc(x);
  const $ = (id) => document.getElementById(id);
  const st = { items: null, ready: null, why: "", sel: null, q: "", detail: false, reveal: null, saved: null };
  let grant = null, grantUntil = 0, back = null, hideTimer = null, importing = false;

  const letter = (s) => (String(s || "?").trim()[0] || "?").toUpperCase();
  const botOf = (src) => (String(src).startsWith("bot:") ? String(src).slice(4) : "");

  // One call, with the proof of the app password when there is one.
  async function call(method, path, body, withGrant) {
    const headers = {};
    if (body !== undefined) headers["content-type"] = "application/json";
    if (withGrant && grant) headers["x-vault-grant"] = grant;
    const res = await fetch(`/api/passwords${path}`, { method, headers, body: body !== undefined ? JSON.stringify(body) : undefined });
    const data = await res.json().catch(() => ({}));
    if (res.status === 401 && data.signin) { try { MB_signedOut(); } catch { /* ignore */ } }
    if (withGrant && res.status === 403) { grant = null; grantUntil = 0; } // the proof ran out: ask again next time
    if (!res.ok) throw Object.assign(new Error(data.error || `HTTP ${res.status}`), { status: res.status });
    return data;
  }

  // Asks for the app password again. Resolves true when the Vault accepted it (good for 5 minutes).
  function ensureGrant(why) {
    if (grant && Date.now() < grantUntil) return Promise.resolve(true);
    return new Promise((resolve) => {
      let done = false;
      const el = MB.dialog({
        title: "Type your app password",
        body: `<p class="k-dtext">${esc(why || "The Vault asks again before it shows a password.")}</p><label class="vt-lbl">App password<input class="k-field" id="vt-grant" type="password" autocomplete="current-password" spellcheck="false"></label><p class="st-error" id="vt-grant-err" role="alert" hidden></p>`,
        onClose: () => { if (!done) resolve(false); },
        actions: [
          { label: "Cancel", onClick: () => { done = true; resolve(false); } },
          { label: "Continue", kind: "primary", onClick: async (d) => {
            const err = d.querySelector("#vt-grant-err");
            try {
              const r = await call("POST", "/unlock", { password: d.querySelector("#vt-grant").value });
              grant = r.grant; grantUntil = Date.now() + (r.seconds - 5) * 1000; done = true; resolve(true); return true;
            } catch (e) { err.hidden = false; err.textContent = e.message; d.querySelector("#vt-grant").select(); return false; }
          } },
        ],
      });
      el?.querySelector("#vt-grant")?.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); el.querySelector("[data-a]:last-child").click(); } });
    });
  }

  async function load() {
    try {
      const s = await call("GET", "/status");
      st.ready = s.ready; st.why = s.why || ""; st.reason = s.reason || "";
      st.items = s.ready ? (await call("GET", "")).items : [];
    } catch (e) { st.ready = false; st.why = e.message; st.items = []; }
    try { st.saved = (await MB.api("GET", "/api/logins")).logins || []; } catch { st.saved = []; }
    if (st.sel && !st.items.some((i) => i.id === st.sel)) { st.sel = null; st.detail = false; }
    paint();
  }

  const shown = () => {
    const q = st.q.trim().toLowerCase();
    return (st.items || []).filter((i) => !q || `${i.name} ${i.site} ${i.username}`.toLowerCase().includes(q));
  };

  function rowHtml(i) {
    const bot = botOf(i.source);
    const chip = !i.reviewed ? `<span class="vt-chip warn">New from ${esc(bot || "a Bot")}</span>` : bot ? `<span class="vt-chip">Added by ${esc(bot)}</span>` : "";
    return `<button type="button" class="vt-row${st.sel === i.id ? " on" : ""}" data-id="${esc(i.id)}"><span class="vt-tile">${esc(letter(i.name))}</span>
      <span class="vt-main"><span class="vt-name">${esc(i.name)}</span><span class="vt-sub">${esc(i.username || i.site || "No user name")}</span>${chip}</span></button>`;
  }

  function detailHtml() {
    const i = (st.items || []).find((x) => x.id === st.sel);
    if (!i) return `<div class="vt-empty"><p>Pick a password to see it here.</p></div>`;
    const r = st.reveal && st.reveal.id === i.id ? st.reveal : null;
    const bot = botOf(i.source);
    const site = /^https?:\/\//i.test(i.site) ? i.site : i.site ? `https://${i.site}` : "";
    return `<div class="vt-card"><div class="vt-head"><span class="vt-tile big">${esc(letter(i.name))}</span><div class="vt-main"><div class="vt-title">${esc(i.name)}</div>
        <div class="vt-sub">${bot ? `${MB.t("Added by {0}", MB.u(bot))} · ` : ""}${MB.t("Changed {0}", esc(new Date(i.updated).toLocaleDateString((window.MBI18N ? MBI18N.locale : "en-US"), { day: "numeric", month: "short", year: "numeric" })))}</div></div></div>
      <div class="vt-f"><span class="vt-k">Site</span><span class="vt-v">${esc(i.site || "No site")}</span>${site ? `<a class="vt-a" href="${esc(site)}" target="_blank" rel="noopener noreferrer">Open</a>` : ""}</div>
      <div class="vt-f"><span class="vt-k">User name</span><span class="vt-v">${esc(i.username || "None")}</span>${i.username ? `<button type="button" class="vt-a" data-act="copy-user">Copy</button>` : ""}</div>
      <div class="vt-f"><span class="vt-k">Password</span><span class="vt-v vt-pw">${r ? esc(r.password) : "••••••••••••"}</span><button type="button" class="vt-a" data-act="${r ? "hide" : "show"}">${r ? "Hide" : "Show"}</button><button type="button" class="vt-a" data-act="copy">Copy</button></div>
      <div class="vt-f"><span class="vt-k">Note</span><span class="vt-v vt-note">${r ? esc(r.note || "No note") : "Shown with the password"}</span></div></div>
      <div class="vt-acts"><button type="button" class="k-btn" data-act="edit">Edit</button><button type="button" class="k-btn danger" data-act="delete">Delete</button></div>`;
  }

  function paint() {
    const body = $("vault-body");
    if (!body || $("vault").hidden) return;
    const bots = MB.bots ? MB.bots() : [];
    if (st.items === null) { body.innerHTML = `<div class="mb-empty"><div class="s">Loading...</div></div>`; return; }
    if (!st.ready) {
      const saved0 = st.saved || [];
      body.innerHTML = `<div class="vt-empty"><div class="vt-card"><div class="vt-title">The Vault is not ready yet</div><p class="vt-sub">${esc(st.why || "It needs a key on the server.")}</p>
        <p class="vt-sub">${st.reason === "no_password" ? "Set an app password on the server, then open the Vault again." : "The server owner sets this up once. The steps are in docs/vault-passwords.md."}</p></div>
        ${saved0.length ? `<details class="vt-saved" open><summary>Saved for Bots only <span class="vt-count">${saved0.length}</span></summary>${saved0.map((l) => `<div class="vt-srow"><span class="vt-main"><span class="vt-name">${esc(l.name)}</span><span class="vt-sub">${esc(l.site || "No site")}</span></span><button type="button" class="vt-a" data-rm="${esc(l.name)}">Remove</button></div>`).join("")}</details>` : ""}</div>`;
      return;
    }
    const list = shown();
    const total = (st.items || []).length;
    const saved = (st.saved || []);
    body.innerHTML = `<div class="vt${st.detail ? " detail" : ""}">
      <div class="vt-bar"><input class="k-field vt-search" type="search" placeholder="Search passwords" aria-label="Search passwords" value="${esc(st.q)}" autocomplete="off">
        <button type="button" class="k-btn primary" data-act="add">Add password</button><button type="button" class="k-btn" data-act="more" aria-haspopup="menu" aria-label="More">More</button></div>
      <div class="vt-cols"><div class="vt-list" role="list">${list.length ? list.map(rowHtml).join("") : total ? `<p class="vt-none">Nothing matches "${esc(st.q)}".</p>` : `<div class="vt-empty"><p><b>No passwords yet.</b></p><p class="vt-sub">Add one, or import a file from Google, Chrome, 1Password and others.</p><div class="vt-acts"><button type="button" class="k-btn primary" data-act="add">Add password</button><button type="button" class="k-btn" data-act="import">Import passwords</button></div></div>`}
        ${saved.length ? `<details class="vt-saved"><summary>Saved for Bots only <span class="vt-count">${saved.length}</span></summary><p class="vt-sub">These were saved before the Vault. Bots can sign in with them, but they can't be shown here.</p>${saved.map((l) => `<div class="vt-srow"><span class="vt-main"><span class="vt-name">${esc(l.name)}</span><span class="vt-sub">${esc(l.site || "No site")}</span></span><button type="button" class="vt-a" data-rm="${esc(l.name)}">Remove</button></div>`).join("")}</details>` : ""}</div>
      <div class="vt-pane">${st.detail ? `<button type="button" class="k-btn vt-back" data-act="close-detail">Back</button>` : ""}${detailHtml()}</div></div></div>`;
  }

  // ---- Add and edit
  const gen = () => {
    const a = "abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789-_.!#$%*+=?", lim = 256 - (256 % a.length), out = [];
    while (out.length < 24) for (const b of crypto.getRandomValues(new Uint8Array(32))) if (b < lim && out.length < 24) out.push(a[b % a.length]);
    return out.join("");
  };
  function form(e = {}) {
    return `<div class="vt-form"><label class="vt-lbl">Site<input class="k-field" data-f="site" value="${esc(e.site || "")}" placeholder="https://example.com" autocomplete="off" spellcheck="false"></label>
      <label class="vt-lbl">User name<input class="k-field" data-f="username" value="${esc(e.username || "")}" autocomplete="off" spellcheck="false"></label>
      <label class="vt-lbl">Password<span class="vt-pwrow"><input class="k-field" data-f="password" type="password" value="${esc(e.password || "")}" autocomplete="new-password" spellcheck="false"><button type="button" class="k-btn" data-t="show">Show</button><button type="button" class="k-btn" data-t="gen">Make one</button></span></label>
      <label class="vt-lbl">Note<textarea class="k-field" data-f="note" rows="3">${esc(e.note || "")}</textarea></label>
      <label class="vt-lbl">Name (optional)<input class="k-field" data-f="name" value="${esc(e.name || "")}" autocomplete="off"></label><p class="st-error" data-err role="alert" hidden></p></div>`;
  }
  const wireForm = (d) => d.addEventListener("click", (ev) => {
    const t = ev.target.closest("[data-t]"), pw = d.querySelector('[data-f="password"]');
    if (!t) return;
    if (t.dataset.t === "gen") { pw.value = gen(); pw.type = "text"; d.querySelector('[data-t="show"]').textContent = "Hide"; }
    else { const on = pw.type === "password"; pw.type = on ? "text" : "password"; t.textContent = on ? "Hide" : "Show"; }
  });
  const read = (d) => Object.fromEntries([...d.querySelectorAll("[data-f]")].map((x) => [x.dataset.f, x.value]));

  async function addDialog() {
    MB.dialog({ title: "Add password", body: form(), actions: [{ label: "Cancel" }, { label: "Save", kind: "primary", onClick: async (d) => {
      try { const r = await call("POST", "", read(d)); st.sel = r.id; await load(); } catch (e) { const p = d.querySelector("[data-err]"); p.hidden = false; p.textContent = e.message; return false; }
    } }] });
    const d = document.querySelector(".k-dialog"); if (d) wireForm(d);
  }
  async function editDialog(i) {
    if (!(await ensureGrant("The Vault asks again before it opens a password to change it."))) return;
    let sec; try { sec = await call("GET", `/${encodeURIComponent(i.id)}/secret`, undefined, true); } catch (e) { return MB.toast(e.message, { kind: "error" }); }
    MB.dialog({ title: "Edit password", body: form({ ...i, ...sec }), actions: [{ label: "Cancel" }, { label: "Save", kind: "primary", onClick: async (d) => {
      try { await call("PUT", `/${encodeURIComponent(i.id)}`, read(d), true); st.reveal = null; await load(); MB.toast("Saved"); } catch (e) { const p = d.querySelector("[data-err]"); p.hidden = false; p.textContent = e.message; return false; }
    } }] });
    const d = document.querySelector(".k-dialog"); if (d) wireForm(d);
  }

  // ---- Show, copy, delete
  async function secretOf(i, why) {
    if (!(await ensureGrant(why))) return null;
    try { return await call("GET", `/${encodeURIComponent(i.id)}/secret`, undefined, true); } catch (e) { MB.toast(e.message, { kind: "error" }); if (e.status === 403) grant = null; return null; }
  }
  const hideNow = () => { clearTimeout(hideTimer); st.reveal = null; paint(); };
  async function act(kind, i) {
    if (kind === "show") {
      const s = await secretOf(i, "Type your app password to show this password."); if (!s) return;
      st.reveal = { id: i.id, ...s }; paint(); clearTimeout(hideTimer); hideTimer = setTimeout(hideNow, 30000);
    } else if (kind === "hide") hideNow();
    else if (kind === "copy") {
      const s = st.reveal?.id === i.id ? st.reveal : await secretOf(i, "Type your app password to copy this password."); if (!s) return;
      try { await navigator.clipboard.writeText(s.password); MB.toast("Password copied"); } catch { MB.toast("Couldn't copy. Use Show and copy it by hand.", { kind: "error" }); }
    } else if (kind === "copy-user") { try { await navigator.clipboard.writeText(i.username); MB.toast("User name copied"); } catch { MB.toast("Couldn't copy.", { kind: "error" }); } }
    else if (kind === "edit") editDialog(i);
    else if (kind === "delete") {
      if (await MB.confirm({ title: `Delete the password for ${i.name}?`, body: "It is removed from the Vault. This can't be undone.", ok: "Delete password", danger: true })) {
        try { await call("DELETE", `/${encodeURIComponent(i.id)}`); st.sel = null; st.detail = false; st.reveal = null; await load(); MB.toast("Password deleted"); } catch (e) { MB.toast(e.message, { kind: "error" }); }
      }
    }
  }

  // ---- Import and export
  function pickFile() {
    const f = document.createElement("input"); f.type = "file"; f.accept = ".csv,text/csv,text/plain";
    f.addEventListener("change", async () => {
      const file = f.files[0]; if (!file) return;
      if (file.size > 10 * 1024 * 1024) return MB.toast("This file is bigger than 10 MB.", { kind: "error" });
      importFlow(await file.text(), file.name);
    });
    f.click();
  }
  const FIELDS = [["site", "Site"], ["username", "User name"], ["password", "Password"], ["name", "Name (optional)"], ["note", "Note (optional)"]];
  async function importFlow(text, fileName, mapping) {
    let r;
    try { r = await call("POST", "/import", { text, mapping, commit: false }); } catch (e) { return MB.toast(e.message, { kind: "error" }); }
    if (r.needsMapping) {
      const opts = (sel) => `<option value="">Not in this file</option>${r.headers.map((h, i) => `<option value="${i}"${sel === i ? " selected" : ""}${h ? ' translate="no"' : ""}>${esc(h || `Column ${i + 1}`)}</option>`).join("")}`;
      MB.dialog({ title: "Which column is which?", body: `<p class="k-dtext">${esc(fileName)} has columns we don't know. Pick the ones that hold the site, the user name and the password.</p>${FIELDS.map(([k, t]) => `<label class="vt-lbl">${t}<select class="k-field" data-m="${k}">${opts(r.mapping[k] ?? null)}</select></label>`).join("")}`,
        actions: [{ label: "Cancel" }, { label: "Continue", kind: "primary", onClick: (d) => {
          const m = {}; d.querySelectorAll("[data-m]").forEach((s) => { m[s.dataset.m] = s.value === "" ? null : +s.value; });
          if (m.password == null || (m.site == null && m.name == null)) { MB.toast("Pick a password column and a site or name column.", { kind: "error" }); return false; }
          setTimeout(() => importFlow(text, fileName, m), 0);
        } }] });
      return;
    }
    const rows = r.samples.map((s) => `<tr><td>${esc(s.site)}</td><td>${esc(s.username)}</td><td>••••••••</td></tr>`).join("");
    MB.dialog({ title: "Import passwords", body: `<p class="k-dtext">${esc(fileName)} · ${esc(r.format)}</p>
      <div class="vt-counts"><div><b>${r.new}</b> new</div><div><b>${r.duplicates}</b> already in the Vault (skipped)</div><div><b>${r.unreadable}</b> could not be read</div></div>
      ${rows ? `<table class="vt-tbl"><tr><th>Site</th><th>User name</th><th>Password</th></tr>${rows}</table>` : ""}
      <div class="vt-warn"><b>After you import, delete this file.</b> It holds your passwords as plain text. The Vault does not keep a copy. If your Downloads folder syncs to the cloud, delete it there too.</div>`,
      actions: [{ label: "Cancel" }, ...(r.new ? [{ label: `Import ${r.new} password${r.new === 1 ? "" : "s"}`, kind: "primary", onClick: async (d) => {
        if (importing) return false; // a second tap must not import twice
        importing = true; d.querySelectorAll("button").forEach((b) => { b.disabled = true; });
        try { const done = await call("POST", "/import", { text, mapping: r.mapping, commit: true }); await load(); await new Promise((x) => setTimeout(x, 0)); MB.dialog({ title: "Done", body: `<p class="k-dtext">${done.new} password${done.new === 1 ? "" : "s"} added.</p><div class="vt-warn"><b>Now delete ${esc(fileName)}.</b> Delete it from your computer and empty the recycle bin. It holds your passwords as plain text.</div>`, actions: [{ label: "I will", kind: "primary" }] }); return false; /* the Done window is open now: do not close it */ }
        catch (e) { MB.toast(e.message, { kind: "error" }); d.querySelectorAll("button").forEach((b) => { b.disabled = false; }); return false; }
        finally { importing = false; }
      } }] : [])] });
  }
  async function exportFlow() {
    if (!(await MB.confirm({ title: "Export your passwords?", body: "The file holds all your passwords as plain text. Keep it somewhere safe and delete it when you are done.", ok: "Continue" }))) return;
    await new Promise((r) => setTimeout(r, 0)); // the question dialog finishes closing first, or it would close the next one
    if (!(await ensureGrant("Type your app password to export."))) return;
    try {
      const r = await call("GET", "/export", undefined, true);
      const a = document.createElement("a"); a.href = URL.createObjectURL(new Blob([r.csv], { type: "text/csv" })); a.download = "vault-passwords.csv"; a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 4000);
      MB.toast(`Exported ${r.count} passwords`);
    } catch (e) { MB.toast(e.message, { kind: "error" }); }
  }

  // ---- The window
  function open() {
    back = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
    st.items = st.items || null; st.detail = false;
    $("vault").hidden = false;
    paint(); load();
    document.querySelector("#vault .vault-modal")?.focus({ preventScroll: true });
  }
  function close() {
    if ($("vault").hidden) return;
    $("vault").hidden = true; $("vault-body").innerHTML = ""; clearTimeout(hideTimer);
    st.reveal = null; st.q = ""; grant = null; grantUntil = 0;
    try { back?.focus({ preventScroll: true }); } catch { /* gone */ }
  }
  MB.openVault = open;
  MB.closeVault = close;

  $("vault-close").addEventListener("click", close);
  $("vault-back").addEventListener("click", close);
  $("vault").addEventListener("mousedown", (e) => { if (e.target === $("vault")) close(); });
  document.addEventListener("keydown", (e) => { if (!$("vault").hidden && e.key === "Escape" && !document.querySelector(".k-dialog, .k-pop")) { e.preventDefault(); close(); } });
  $("vault-body").addEventListener("input", (e) => {
    if (!e.target.matches(".vt-search")) return;
    st.q = e.target.value; const pos = e.target.selectionStart; paint();
    const s = $("vault-body").querySelector(".vt-search"); s.focus(); try { s.setSelectionRange(pos, pos); } catch { /* ignore */ }
  });
  $("vault-body").addEventListener("click", async (e) => {
    const row = e.target.closest(".vt-row");
    if (row) { st.sel = row.dataset.id; st.detail = true; st.reveal = null; paint(); call("GET", `/${encodeURIComponent(st.sel)}`).then(() => { const it = st.items.find((x) => x.id === st.sel); if (it && !it.reviewed) { it.reviewed = true; paint(); } }).catch(() => {}); return; }
    const rm = e.target.closest("[data-rm]");
    if (rm) {
      if (await MB.confirm({ title: `Remove ${rm.dataset.rm}?`, body: "Bots won't be able to sign in with it any more.", ok: "Remove", danger: true })) {
        try { await MB.api("DELETE", `/api/logins/${encodeURIComponent(rm.dataset.rm)}`); await load(); MB.toast("Login removed"); } catch (err) { MB.toast(err.message, { kind: "error" }); }
      }
      return;
    }
    const b = e.target.closest("[data-act]"); if (!b) return;
    const k = b.dataset.act, cur = (st.items || []).find((x) => x.id === st.sel);
    if (k === "add") addDialog();
    else if (k === "import") pickFile();
    else if (k === "close-detail") { st.detail = false; st.reveal = null; paint(); }
    else if (k === "more") MB.menu(b, [{ label: "Import passwords", icon: "csv", onClick: pickFile }, { label: "Export passwords", icon: "dl", onClick: exportFlow }], { title: "Vault" });
    else if (cur) act(k, cur);
  });
})();
