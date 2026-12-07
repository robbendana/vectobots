// Settings > You > "This device": install the app, and sign out of this device.
(() => {
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const ios = /iPhone|iPad|iPod/.test(navigator.userAgent);
  const installState = () => {
    const i = window.MB_install || {};
    if (i.installed) return { chip: "Installed", sub: "{{product}} opens from your home screen like an app." };
    if (i.prompt) return { button: true, sub: "Put {{product}} on your home screen. It opens full screen, like an app." };
    if (ios) return { sub: "In Safari, tap Share, then Add to Home Screen." };
    return { sub: "Open your browser menu and pick Install app." };
  };

  MB.settingsTab({
    id: "device", title: "This device", heading: "This device", order: 90, page: "you",
    words: "install app home screen pwa sign out log out logout session phone",
    render(el) {
      const draw = () => {
        const s = installState();
        el.innerHTML = `<div class="d-card">
            <div class="mb-row srow"><div class="grow"><div class="s-t">App</div>${s.button || s.chip ? "" : `<div class="mb-sub">${esc(s.sub)}</div>`}${MB.learn("install-app")}</div>
              <div class="s-acts">${s.button ? `<button class="mb-btn sm" data-install>Install app</button>` : s.chip ? `<span class="mb-chip ok">${esc(s.chip)}</span>` : ""}</div></div>
            <div class="mb-row srow"><div class="grow"><div class="s-t">Signed in</div></div>
              <div class="s-acts"><button class="mb-btn sm" data-signout>Sign out</button></div></div>
          </div>`;
      };
      draw();
      addEventListener("mb-install", () => { if (el.isConnected) draw(); });
      el.onclick = async (e) => {
        if (e.target.closest("[data-install]")) {
          const p = window.MB_install && MB_install.prompt;
          if (!p) return draw();
          p.prompt();
          const r = await p.userChoice.catch(() => null);
          if (r && r.outcome === "accepted") MB_install.installed = true;
          MB_install.prompt = null;
          draw();
        } else if (e.target.closest("[data-signout]")) {
          const f = Object.assign(document.createElement("form"), { method: "post", action: "/logout" });
          document.body.append(f);
          f.submit();
        }
      };
    },
  });
})();
