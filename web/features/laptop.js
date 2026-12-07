// Settings > Computer > Laptop: let chosen Bots see and use your laptop through the small helper app.
// Off for every Bot until you switch it on. Stop takes back every approval at once.
(() => {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const fail = (err) => (err && err.message) || "Something went wrong. Try again.";
  const sw = (on, attrs, label) => `<button type="button" class="switch ${on ? "on" : ""}" role="switch" aria-checked="${!!on}" aria-label="${esc(label)}" ${attrs}><span></span></button>`;

  MB.settingsTab({
    id: "laptop", title: "Laptop", heading: "Laptop", order: 45, page: "computer",
    words: "laptop computer windows control screen mouse keyboard helper pair stop bot controlling",
    lead: "Let chosen Bots see and use your own computer. A small helper app runs on it.",
    async summary() {
      const l = await MB.api("GET", "/api/laptop");
      if (!l.paired) return "Set up once";
      if (l.paused) return { text: "Stopped", needs: true };
      const n = l.bots.filter((b) => b.enabled).length;
      return `${l.online ? "Connected" : "Not connected"}, ${n} ${n === 1 ? "Bot has" : "Bots have"} it`;
    },
    async render(el) {
      let code = "";
      let note = "";
      let timer = 0;
      let waiting = false; // the setup file was just downloaded: look more often until the helper says it is connected
      // The helper itself, with a fresh code inside. Open it once; it then starts by itself at every sign-in.
      const startSetup = async () => {
        const r = await fetch("/api/laptop/setup-file", { method: "POST", credentials: "same-origin" });
        if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error || "Something went wrong. Try again.");
        const a = document.createElement("a");
        a.href = URL.createObjectURL(await r.blob());
        a.download = "VectoBots-Helper-Setup.exe";
        document.body.appendChild(a); a.click(); a.remove();
        setTimeout(() => URL.revokeObjectURL(a.href), 10000);
        waiting = true;
      };
      const draw = async () => {
        let l;
        try { l = await MB.api("GET", "/api/laptop"); } catch (err) { el.innerHTML = `<div class="st-warn" role="alert">${esc(fail(err))}</div>`; return; }
        const status = !l.paired ? ["Set up once", ""] : l.paused ? ["Stopped", "bad"] : l.online && l.outdated ? ["Updating", ""] : l.online ? ["Connected", "ok"] : ["Not connected", ""];
        if (l.online && waiting) { waiting = false; MB.toast("Connected"); }
        el.innerHTML = `
          ${note ? `<div class="st-warn" role="alert">${esc(note)}</div>` : ""}
          ${l.active ? `<div class="st-warn" role="status">${esc(l.active)} is controlling your laptop now.</div>` : ""}
          <div class="d-card">
            <div class="mb-row srow"><div class="grow"><div class="s-t">${esc(l.helper || "Your laptop")}</div>
              <div class="mb-sub">${!l.paired ? (waiting ? "Open the file you downloaded. This turns to Connected by itself." : "") : l.online ? `The helper is running${l.screen ? ` (screen ${l.screen.w} by ${l.screen.h})` : ""}.` : "Connects by itself when your laptop is on."}${MB.learn("laptop-control")}</div></div>
              <div class="s-acts">${l.paired ? `<span class="mb-chip ${status[1]}">${status[0]}</span>` : ""}</div></div>
            ${code ? `<div class="mb-row srow"><div class="grow"><div class="s-t mono" style="font-size:22px;letter-spacing:.08em">${esc(code)}</div>
              <div class="mb-sub">Enter this code in the helper. It works for 10 minutes.</div></div></div>` : ""}
            <div class="mb-row srow"><div class="grow"><div class="s-t">Pairing</div></div>
              <div class="s-acts">${l.setup_ready ? `<button class="mb-btn sm" data-setup>${l.paired ? "Set up again" : "Set up"}</button>` : `<button class="mb-btn sm" data-code>${l.paired ? "Pair again" : "Make a pairing code"}</button>`}
              ${l.paired ? `<button class="mb-btn sm" data-unpair>Unpair</button>` : ""}</div></div>
            ${l.paired ? `<div class="mb-row srow"><div class="grow"><div class="s-t">Stop</div>
              <div class="mb-sub">${l.paused ? "Laptop control is stopped. No Bot can use your laptop until you start it again." : "Ends every session now and blocks laptop control. You can also click the red banner on the laptop, or press Ctrl+Alt+End."}</div></div>
              <div class="s-acts">${l.paused ? `<button class="mb-btn sm" data-resume>Start again</button>` : `<button class="mb-btn sm danger" data-stop>Stop everything</button>`}</div></div>` : ""}
          </div>
          <h3 class="mb-section-title">Which Bots may use it</h3>
          <div class="d-card">${l.bots.map((b) => `<div class="mb-row srow">
            ${MB.bot(b.id) ? MB.avatarP(MB.bot(b.id), 28, { identity: true }) : ""}
            <div class="grow"><div class="s-t">${esc(b.name)}</div><div class="mb-sub">${b.enabled ? "May ask to use your laptop. You approve on a card." : "Off"}</div>${MB.aiCost(b.id) ? `<div class="mb-sub s-cost">${esc(MB.aiCost(b.id))}</div>` : ""}</div>
            <div class="s-acts">${sw(b.enabled, `data-bot="${esc(b.id)}"`, `Let ${b.name} use your laptop`)}</div></div>`).join("")}</div>
          <p class="mb-sub" style="margin:10px 4px"><span>Vault, banking and sign-in pages always blocked.</span></p>`;
      };
      const poll = () => { clearTimeout(timer); timer = setTimeout(() => { if (el.isConnected) { draw().then(poll); } }, waiting ? 2000 : 5000); };
      el.onclick = async (e) => {
        const t = e.target.closest("button");
        if (!t) return;
        try {
          if (t.hasAttribute("data-setup")) {
            await startSetup();
          } else if (t.hasAttribute("data-code")) code = (await MB.api("POST", "/api/laptop/pair-code")).code;
          else if (t.hasAttribute("data-unpair")) { if (!confirm("Unpair this laptop? The helper stops working until you pair it again.")) return; await MB.api("POST", "/api/laptop/unpair"); code = ""; }
          else if (t.hasAttribute("data-stop")) { await MB.api("POST", "/api/laptop/stop"); MB.toast("Stopped"); }
          else if (t.hasAttribute("data-resume")) await MB.api("POST", "/api/laptop/resume");
          else if (t.dataset.bot) {
            const on = t.getAttribute("aria-checked") !== "true";
            await MB.api("POST", `/api/laptop/bots/${encodeURIComponent(t.dataset.bot)}`, { enabled: on });
            // Switching on needs nothing from you when the helper is already there: it says so and the Bot can start.
            // A switch never sits dead: with no helper set up yet, switching it on starts the setup right here.
            if (on) {
              const now = await MB.api("GET", "/api/laptop");
              if (now.online && !now.outdated) MB.toast("Connected");
              else if (!now.paired || now.setup_ready && !now.online && !waiting) await startSetup();
            }
          }
          else return;
          note = "";
        } catch (err) { note = fail(err); }
        await draw();
      };
      await draw();
      poll();
    },
  });
})();
