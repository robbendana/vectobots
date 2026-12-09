// Inherited apps (spec 2.8): apps connected in the user's ChatGPT or Claude plan. In each Bot's settings, under
// "Runs on": one line and a switch (off until the user says yes). In Apps: a one-time question.
// Server: /api/inherit (features/inherit.rs). A Bot on an API key or Pi has nothing to inherit: no line at all.
(() => {
  const { esc } = MB;
  const T = {
    en: {
      uses: "Uses the apps connected to your {plan} account", see: "See the apps", hide: "Hide the apps", allow: "Let this Bot use them",
      allowFor: "Let {name} use the apps connected to your {plan} account",
      rule: "Bots read without asking. They ask before they send, delete or change anything. To add or remove an app, open your {plan} settings.",
      askTitle: "Your {plan} account has apps connected. Let {bot} use them?", askSub: "{bot} can read with them. It asks you before it sends, deletes or changes anything. Other Bots stay off until you turn them on in their settings.",
      yes: "Yes", notNow: "Not now", appsTitle: "Apps from your AI account", failed: "Couldn't save that.", or: " or ", chatgpt: "ChatGPT", claude: "Claude", antigravity: "Antigravity",
      agyHead: "Antigravity plugins on this server",
      agyNone: "No extra marketplace plugins are installed on this server yet.",
      agyNote: "Antigravity installs marketplace plugins separately on each computer (plugins on your laptop stay on your laptop). Any shared apps connected in VectoBots already work across every Bot.",
    },
    es: {
      uses: "Usa las apps conectadas a tu cuenta de {plan}", see: "Ver las apps", hide: "Ocultar las apps", allow: "Permitir que este Bot las use",
      allowFor: "Permitir que {name} use las apps conectadas a tu cuenta de {plan}",
      rule: "Los Bots leen sin preguntar. Preguntan antes de enviar, borrar o cambiar algo. Para agregar o quitar una app, abre los ajustes de {plan}.",
      askTitle: "Tu cuenta de {plan} tiene apps conectadas. ¿Dejas que {bot} las use?", askSub: "{bot} puede leer con ellas. Te pregunta antes de enviar, borrar o cambiar algo. Los demás Bots siguen apagados hasta que los actives en sus ajustes.",
      yes: "Sí", notNow: "Ahora no", appsTitle: "Apps de tu cuenta de IA", failed: "No se pudo guardar.", or: " o ", chatgpt: "ChatGPT", claude: "Claude", antigravity: "Antigravity",
      agyHead: "Plugins de Antigravity en este servidor",
      agyNone: "Todavía no hay plugins extra del catálogo instalados en este servidor.",
      agyNote: "Antigravity instala los plugins del catálogo por separado en cada computadora (los de tu laptop se quedan en tu laptop). Las apps compartidas que conectes en VectoBots ya funcionan en todos tus Bots.",
    },
  };
  const lang = () => {
    let l = "";
    try { l = MB.lang || document.documentElement.lang || navigator.language || "en"; } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = T[lang()][key] ?? T.en[key] ?? key;
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => esc(vars[k] ?? m)) : s;
  };

  let state = null; // the last answer of GET /api/inherit
  const opened = new Set(); // Bot ids whose "See the apps" is open
  const row = (id) => state?.bots.find((b) => b.id === id);

  async function load() {
    try { state = await MB.api("GET", "/api/inherit"); } catch { /* keep what we have */ }
    paintAll();
  }

  const planKey = (p) => (p === "ChatGPT" ? "chatgpt" : p === "Antigravity" ? "antigravity" : "claude");

  function line(b) {
    const plan = t(planKey(b.plan));
    const open = opened.has(b.id);
    return `<div class="ih-main"><div class="ih-text"><div class="ih-line">${t("uses", { plan })}</div>
        <button type="button" class="ih-see" data-ih-see="${esc(b.id)}" aria-expanded="${open}">${open ? t("hide") : t("see")}</button></div>
      <div class="ih-switch"><span class="ih-sw-l">${t("allow")}</span><button type="button" class="switch ${b.on ? "on" : ""}" role="switch" aria-checked="${b.on}" aria-label="${t("allowFor", { name: MB.bot(b.id)?.name || "", plan })}" data-ih-sw="${esc(b.id)}"><span></span></button></div></div>
      ${open ? `<div class="ih-fold"><p>${t("rule", { plan })} ${MB.learn("which-ai")}</p></div>` : ""}`;
  }

  function paintBox(box) {
    const b = state && row(box.dataset.inherit);
    box.hidden = !b || !b.canInherit;
    box.innerHTML = box.hidden ? "" : line(b);
  }

  function paintAgy(el) {
    const list = state?.agyPlugins;
    if (!Array.isArray(list)) { el.innerHTML = ""; return; }
    const chips = list.length ? `<div class="ih-agy-chips">${list.map((n) => `<span class="mb-chip">${esc(n)}</span>`).join("")}</div>`
      : `<div class="mb-sub">${t("agyNone")}</div>`;
    el.innerHTML = `<div class="ih-agy"><div class="ih-line">${t("agyHead")}</div>${chips}<p class="mb-sub ih-agy-note">${t("agyNote")}</p></div>`;
  }

  function paintAll() {
    document.querySelectorAll("[data-inherit]").forEach(paintBox);
    document.querySelectorAll("[data-inherit-card]").forEach(paintCard);
    document.querySelectorAll("[data-inherit-agy]").forEach(paintAgy);
  }

  // Called by the Bot settings sheet (app.js) for each box under "Runs on".
  MB.inheritMount = (box) => {
    if (!box.dataset.wired) {
      box.dataset.wired = "1";
      box.addEventListener("click", async (e) => {
        const see = e.target.closest("[data-ih-see]"), sw = e.target.closest("[data-ih-sw]");
        if (see) { const id = see.dataset.ihSee; opened.has(id) ? opened.delete(id) : opened.add(id); paintAll(); }
        if (sw) {
          const id = sw.dataset.ihSw, b = row(id);
          if (!b) return;
          try { await MB.api("PUT", `/api/inherit/${encodeURIComponent(id)}`, { on: !b.on }); await load(); } catch (err) { MB.toast(err.message || t("failed"), { kind: "error" }); }
        }
      });
    }
    paintBox(box);
    if (!state) load();
  };
  MB.inheritAgyMount = (el) => {
    if (!el) return;
    paintAgy(el);
    if (!state) load();
  };

  // The one-time question, in Apps.
  function paintCard(host) {
    const show = !!state?.showCard;
    host.closest("section")?.toggleAttribute("hidden", !show);
    if (!show) return void (host.innerHTML = "");
    // Yes turns on the main Bot only (the server picks it; else the first Bot that can use the apps).
    const mainId = (state.mainBot && (state.mainBot.id || state.mainBot)) || state.bots.find((b) => b.canInherit)?.id;
    const mb = state.bots.find((b) => b.id === mainId) || state.bots.find((b) => b.canInherit);
    const plan = t(planKey(mb?.plan));
    const bot = state.question?.bot || (state.mainBot && state.mainBot.name) || MB.bot?.(mb?.id)?.name || mb?.name || "";
    host.innerHTML = `<div class="d-card ih-card"><div class="ih-card-t">${state.question?.title ? esc(state.question.title) : t("askTitle", { plan, bot })}</div><div class="mb-sub">${t("askSub", { bot })}</div>
      <div class="ih-card-b"><button type="button" class="mb-btn" data-ih-ans="yes">${t("yes")}</button><button type="button" class="mb-btn" data-ih-ans="no">${t("notNow")}</button></div></div>`;
  }

  // Called by the Apps page (accounts.js) for the slot under "Your apps".
  MB.inheritCard = (slot) => {
    if (!slot) return;
    slot.dataset.inheritCard = "1";
    slot.addEventListener("click", async (e) => {
      const a = e.target.closest("[data-ih-ans]");
      if (!a) return;
      try { state = await MB.api("POST", "/api/inherit/asked", { answer: a.dataset.ihAns }); paintAll(); } catch (err) { MB.toast(err.message || t("failed"), { kind: "error" }); }
    });
    paintCard(slot);
    load();
  };
  MB.on("bots", () => { if (state) load(); });
})();
