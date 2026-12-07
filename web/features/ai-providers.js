// MegaBots feature: Settings > AI accounts > "Connect a provider". Paste a key; the server recognises the service,
// checks the key, lists the models and switches it on. The key goes to the server and is never shown again.
(() => {
  const { esc } = MB;
  const HELP = "https://robbendana.github.io/VectoBots-Help/";
  let el = null;
  let busy = false;
  let ask = null; // set when a key wasn't recognised: { key, services }
  let note = null; // { ok, text }
  let confirming = null; // id of the provider whose Remove asks "sure?"

  const mine = () => (MB.providers ? MB.providers() : []).filter((p) => p.apiKey && (p.keySource || p.custom));

  function rows() {
    const list = mine();
    if (!list.length) return "";
    return `<div class="d-card"><div class="mb-card-head">Connected</div>${list.map((p) => `<div class="mb-row srow">
      <div class="grow"><div class="s-t">${esc(p.label)}</div>
        <div class="mb-sub s-data">${p.keySource === "server" ? "Key set up on the server" : p.keySource ? "Key saved here" : "No key yet"}${p.models ? ` · ${p.models} models` : ""}${p.ready || !p.keySource ? "" : ` · ${esc(p.why || "Not ready")}`}</div></div>
      <div class="s-acts">
        ${p.custom ? `<button type="button" class="mb-btn sm" data-refresh="${esc(p.id)}">Refresh models</button>` : ""}
        ${p.keySource === "app" || p.custom ? `<button type="button" class="mb-btn sm ${confirming === p.id ? "danger" : ""}" data-remove="${esc(p.id)}">${confirming === p.id ? "Sure? Remove" : "Remove"}</button>` : ""}
      </div></div>`).join("")}</div>`;
  }

  function paint() {
    if (!el?.isConnected) return;
    const saved = el.querySelector("#ap-key")?.value || "";
    const back = MB.aiReturnName?.();
    el.innerHTML = `<div class="d-card"><div class="mb-card-head">Connect a provider</div>
      ${back != null ? `<button type="button" class="mb-btn ghost apk-back" data-ap-back>${esc(back ? MB.t("Back to {0}", back) : MB.t("Back"))}</button>` : ""}
      <form class="apk-form" data-form autocomplete="off">
        <input class="mb-input apk-key" id="ap-key" type="password" placeholder="Paste an API key" aria-label="API key" autocomplete="off" name="vb-provider-key" data-1p-ignore data-lpignore="true" data-bwignore data-form-type="other" spellcheck="false" autocapitalize="off" ${busy ? "disabled" : ""} />
        ${ask ? `<div class="apk-ask"><label class="mb-sub" for="ap-svc">Which service is this key from?</label>
          <select class="mb-input s-select" id="ap-svc">${ask.services.map((s) => `<option value="${esc(s.id)}">${esc(s.label)}</option>`).join("")}<option value="">Another service...</option></select>
          <input class="mb-input" id="ap-addr" type="url" placeholder="https://api.example.com/v1" aria-label="Service address" hidden /></div>` : ""}
        <button type="submit" class="mb-btn primary" ${busy ? "disabled" : ""}>${busy ? "Checking..." : "Connect"}</button>
      </form>
      ${note ? `<div class="apk-note ${note.ok ? "ok" : "bad"}" role="status">${esc(note.text)}</div>` : ""}
      <div class="mb-sub apk-learn">${MB.learn("which-ai")}</div></div>
      ${rows()}`;
    const k = el.querySelector("#ap-key");
    if (k && saved) k.value = saved;
  }

  async function connect() {
    const key = el.querySelector("#ap-key").value.trim();
    if (!key || busy) return;
    const svc = el.querySelector("#ap-svc"), addr = el.querySelector("#ap-addr");
    const body = { key };
    if (svc) {
      if (svc.value) body.service = svc.value;
      else if (!addr.value.trim()) { note = { ok: false, text: "Type the address of the service." }; paint(); return; }
      else body.address = addr.value.trim();
    }
    busy = true; note = null; paint();
    // Say which service the key looks like while the server checks it (worked out from the key alone, instantly).
    try { const d = await MB.api("POST", "/api/providers/detect", { key }); if (!svc) { note = { ok: true, text: d.label ? MB.t("Checking with {0}…", d.label) : MB.t("Checking which service this key is from…") }; paint(); } } catch { /* the check goes on without it */ }
    try {
      // It never waits for ever: the server gives up after 75 seconds, and so does this screen a little later.
      const slow = new Promise((_, no) => setTimeout(() => no(new Error(MB.t("Still no answer after a minute. Look under Connected below; if it is not there, try again."))), 90000));
      const r = await Promise.race([MB.api("POST", "/api/providers/connect", body), slow]);
      if (r.unknown) {
        ask = { services: await MB.api("GET", "/api/providers/services") };
        note = { ok: false, text: "I couldn't tell which service this key is from." };
      } else {
        ask = null;
        const parts = [`Connected to ${r.label}.`, r.models ? `${r.models} models found.` : ""];
        if (r.tested === true) parts.push("A test message worked.");
        if (r.tested === false) parts.push(`The key works, but a test message failed: ${r.testError || "unknown error"}`);
        note = { ok: r.tested !== false, text: parts.filter(Boolean).join(" ") };
        el.querySelector("#ap-key").value = "";
        if (MB.aiReturnName?.() != null) { MB.toast(MB.t("{0} is ready", r.label)); busy = false; paint(); return void MB.aiBack(r.id); }
        MB.toast(`${r.label} is ready. Pick it in "Which AI each Bot uses".`);
      }
    } catch (err) { note = { ok: false, text: err.message || "Couldn't connect that key." }; }
    busy = false;
    const keep = el.querySelector("#ap-key")?.value;
    paint();
    if (keep && el.querySelector("#ap-key")) el.querySelector("#ap-key").value = keep;
  }

  async function act(btn) {
    const id = btn.dataset.refresh || btn.dataset.remove;
    if (btn.dataset.remove) {
      if (confirming !== id) { confirming = id; paint(); setTimeout(() => { if (confirming === id) { confirming = null; paint(); } }, 4000); return; }
      confirming = null;
    }
    btn.disabled = true;
    try {
      if (btn.dataset.refresh) { const r = await MB.api("POST", `/api/providers/${encodeURIComponent(id)}/refresh`); MB.toast(`${r.label}: ${r.models} models.`); }
      else { await MB.api("DELETE", `/api/providers/${encodeURIComponent(id)}`); MB.toast("Removed."); }
    } catch (err) { MB.toast(err.message || "Couldn't do that.", { kind: "error" }); }
    paint();
  }

  MB.on("resync", () => { if (el?.isConnected && !busy && !el.contains(document.activeElement?.closest?.("input,select"))) paint(); });

  MB.settingsTab({
    id: "ai-providers", title: "Connect a provider", order: 5, page: "ai",
    words: "api key provider openai gemini google anthropic deepseek openrouter groq xai mistral together connect paste key model",
    summary() { const n = mine().length; return n ? `${n} connected` : "Paste a key to connect one"; },
    render(host) {
      el = host;
      host.onsubmit = (e) => { e.preventDefault(); connect(); };
      host.onclick = (e) => {
        if (e.target.closest("[data-ap-back]")) return void MB.aiBack(null);
        const b = e.target.closest("[data-refresh],[data-remove]"); if (b) act(b);
      };
      // A different key starts again: the service is worked out from it afresh.
      host.oninput = (e) => {
        if (e.target.id !== "ap-key" || !ask) return;
        const v = e.target.value; ask = null; note = null; paint();
        const k = el.querySelector("#ap-key"); k.value = v; k.focus();
      };
      host.onchange = (e) => { if (e.target.id === "ap-svc") el.querySelector("#ap-addr").hidden = !!e.target.value; };
      paint();
    },
  });
})();
