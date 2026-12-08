// MegaBots feature: Bots that act on their own (master spec 2.6).
//  1. The dial: a row "On its own" in Bot settings, four choices, the last two are Pro.
//  2. Skills this Bot has learned: a tucked list under More, with Remove.
//  3. The "Changed ... Undo" card in the chat, after a Bot changed a setting with your OK.
// Every word is in T (English and Mexican Spanish). The server enforces the dial; this page only shows and sets it.
(() => {
  const esc = (x) => MB.esc(x);
  const T = {
    en: {
      onItsOwn: "On its own", dialHelp: "How much {name} does without being asked. Spending, sending and deleting always wait for your tap.",
      quiet: "Only when I ask", quietAbout: "Answers what you write. Never starts anything.",
      suggest: "Suggest", suggestAbout: "Adds one idea after finishing, only inside a reply you asked for.",
      check_in: "Check in", check_inAbout: "Messages you once or twice a day when something is worth knowing. Never in quiet hours. Uses one short run a day.",
      act_first: "Act first", act_firstAbout: "Also starts safe work that can be undone, then tells you. You can tap Undo it.",
      pro: "Pro", needsPro: "Acting on its own is part of Pro.", sentToday: "In the last day: {n} of {max}",
      noticedShort: "noticed something", didShort: "did this on its own", noticed: "{name} noticed", didOnOwn: "{name} did this on its own", useful: "Useful", notNow: "Not now", lessLike: "Less like this", keepIt: "Keep it", undoIt: "Undo it",
      turnDown: "Turn {name} down to {to}?", yes: "Yes", no: "No", youSaid: "You said: {answer}",
      suggestion: "{why} Turn it to {to}?", turnTo: "Turn to {to}", failed: "That did not work. Try again.",
      skillsH: "Skills this Bot has learned", skillsNone: "None yet. A Bot asks you first before it saves one.", skillsLoading: "Loading...",
      skillShared: "Shared: every Bot on the same AI sign-in can use it.", skillMine: "Saved by {name} with your OK.",
      remove: "Remove", removeX: "Remove {name}", removeAsk: "Remove the skill {skill}?", removeBody: "It is put aside, not erased. Bots stop using it.", removed: "Removed {skill}.",
      undoneDial: "Undone. On its own for {label} is back to {from}.", on: "on", off: "off", doneQuietStart: "Quiet hours now start at {to} (was {from})", doneQuietEnd: "Quiet hours now end at {to} (was {from})", doneZone: "Your time zone is now {to} (was {from})", doneCheckinTime: "The daily check-in is now at {to} (was {from})", doneCheckins: "Daily check-ins are now {to} (was {from})", doneDial: "On its own for {label} is now {to} (was {from})",
      changed: "Changed {label}", fromTo: "From {from} to {to}", undo: "Undo", undone: "Undone. {label} is back to {from}.", cantUndo: "It was changed again since, so it cannot be undone here.",
    },
    es: {
      onItsOwn: "Por su cuenta", dialHelp: "Cuánto hace {name} sin que se lo pidas. Gastar, enviar y borrar siempre esperan tu toque.",
      quiet: "Solo cuando le pido", quietAbout: "Responde lo que escribes. Nunca empieza nada.",
      suggest: "Sugerir", suggestAbout: "Agrega una idea al terminar, solo dentro de una respuesta que pediste.",
      check_in: "Avisar", check_inAbout: "Te escribe una o dos veces al día cuando hay algo que vale la pena saber. Nunca en horas de silencio. Usa una corrida corta al día.",
      act_first: "Actuar primero", act_firstAbout: "También empieza trabajo seguro que se puede deshacer, y luego te avisa. Puedes tocar Deshacerlo.",
      pro: "Pro", needsPro: "Actuar por su cuenta es parte de Pro.", sentToday: "En el último día: {n} de {max}",
      noticedShort: "notó algo", didShort: "hizo esto por su cuenta", noticed: "{name} notó algo", didOnOwn: "{name} hizo esto por su cuenta", useful: "Útil", notNow: "Ahora no", lessLike: "Menos así", keepIt: "Dejarlo", undoIt: "Deshacerlo",
      turnDown: "¿Bajar a {name} a {to}?", yes: "Sí", no: "No", youSaid: "Dijiste: {answer}",
      suggestion: "{why} ¿Cambiar a {to}?", turnTo: "Cambiar a {to}", failed: "No funcionó. Inténtalo de nuevo.",
      skillsH: "Habilidades que este Bot aprendió", skillsNone: "Ninguna todavía. Un Bot te pregunta antes de guardar una.", skillsLoading: "Cargando...",
      skillShared: "Compartida: todos los Bots con la misma cuenta de IA pueden usarla.", skillMine: "Guardada por {name} con tu permiso.",
      remove: "Quitar", removeX: "Quitar {name}", removeAsk: "¿Quitar la habilidad {skill}?", removeBody: "Se aparta, no se borra. Los Bots dejan de usarla.", removed: "Se quitó {skill}.",
      undoneDial: "Deshecho. Por su cuenta para {label} volvió a {from}.", on: "activados", off: "desactivados", doneQuietStart: "Las horas de silencio ahora empiezan a las {to} (antes {from})", doneQuietEnd: "Las horas de silencio ahora terminan a las {to} (antes {from})", doneZone: "Tu zona horaria ahora es {to} (antes {from})", doneCheckinTime: "El aviso diario ahora es a las {to} (antes {from})", doneCheckins: "Los avisos diarios ahora están {to} (antes {from})", doneDial: "Por su cuenta para {label} ahora es {to} (antes {from})",
      changed: "Cambió {label}", fromTo: "De {from} a {to}", undo: "Deshacer", undone: "Deshecho. {label} volvió a {from}.", cantUndo: "Se cambió otra vez, así que no se puede deshacer aquí.",
    },
  };
  const t = (k, v = {}) => {
    const lang = (document.documentElement.lang || navigator.language || "en").toLowerCase().startsWith("es") ? "es" : "en";
    return String((T[lang] && T[lang][k]) ?? T.en[k] ?? k).replace(/\{(\w+)\}/g, (_, n) => (v[n] ?? ""));
  };
  const levelName = (id) => t(id);
  const DONE = { quiet_start: "doneQuietStart", quiet_end: "doneQuietEnd", timezone: "doneZone", proactive_checkin_time: "doneCheckinTime", proactive_checkins: "doneCheckins", dial: "doneDial" };
  const rawName = (c, v) => c.key === "dial" ? levelName(v) : c.key === "proactive_checkins" ? t(v === "off" ? "off" : "on") : v;
  const doneText = (c) => DONE[c.key] ? t(DONE[c.key], { label: c.label, from: rawName(c, c.from), to: rawName(c, c.to) }) : (c.text || t("changed", { label: c.label }));

  const state = { data: null, skills: {}, dials: new Set(), lists: new Set() };

  async function loadDial() {
    try { state.data = await MB.api("GET", "/api/proactivity"); } catch (err) { console.error(err); }
    refresh();
  }
  const rowOf = (id) => state.data?.bots?.find((b) => b.botId === id);
  MB.proactiveRowLabel = () => t("onItsOwn");
  MB.proactiveLabel = (id) => { const r = rowOf(id); return r ? levelName(r.effective) : ""; };

  function dialHtml(bot) {
    const d = state.data, r = rowOf(bot.id);
    if (!d || !r) return `<div class="mb-sub">${t("skillsLoading")}</div>`;
    const choices = d.levels.map((l) => {
      const locked = MB.saas === true && l.pro && !d.pro, on = r.effective === l.id;
      return `<button type="button" class="mb-row pa-choice ${on ? "on" : ""}" role="radio" aria-checked="${on}" data-pa-level="${esc(l.id)}" ${locked ? 'aria-disabled="true"' : ""}>
        <span class="pa-dot" aria-hidden="true"></span>
        <span class="grow"><span class="d-title">${esc(t(l.id))}</span>${MB.saas === true && l.pro ? ` <span class="mb-chip pa-pro">${t("pro")}</span>` : ""}<span class="mb-sub pa-about">${esc(t(l.id + "About"))}</span></span></button>`;
    }).join("");
    const note = r.limit ? `<div class="mb-sub pa-count">${esc(t("sentToday", { n: r.sentToday, max: r.limit }))}</div>` : "";
    const sg = r.suggestion ? `<div class="pa-suggest" role="status"><span>${esc(t("suggestion", { why: r.suggestion.why, to: levelName(r.suggestion.to) }))}</span><button type="button" class="mb-btn sm" data-pa-level="${esc(r.suggestion.to)}">${esc(t("turnTo", { to: levelName(r.suggestion.to) }))}</button></div>` : "";
    return `<div class="mb-sub pa-help">${esc(t("dialHelp", { name: bot.name }))}</div><div class="d-card pa-card" role="radiogroup" aria-label="${esc(t("onItsOwn"))}">${choices}</div>${note}${sg}`;
  }

  function paintDial(box, bot) {
    box.innerHTML = dialHtml(bot);
    const val = document.querySelector('[data-fold="proactive"] .d-fv');
    if (val) val.textContent = MB.proactiveLabel(bot.id);
  }

  async function setLevel(bot, level) {
    const d = state.data, l = d?.levels.find((x) => x.id === level);
    if (l?.pro && !d.pro) return MB.toast(t("needsPro"), { kind: "error" });
    try {
      await MB.api("PUT", `/api/bots/${bot.id}/proactivity`, { level });
      await loadDial();
    } catch (err) { MB.toast(err.message || t("failed"), { kind: "error" }); }
  }

  MB.detailsSection({
    id: "proactive", order: 5,
    render(box, bot) {
      state.dials.add(box);
      paintDial(box, bot);
      if (!state.data) loadDial();
      if (!box.dataset.wired) {
        box.dataset.wired = "1";
        box.addEventListener("click", (e) => {
          const b = e.target.closest("[data-pa-level]");
          const bt = MB.bot(MB.activeBot());
          if (b && bt) setLevel(bt, b.dataset.paLevel);
        });
      }
    },
  });

  // ---- Skills this Bot has learned

  async function loadSkills(bot) {
    try { state.skills[bot.id] = (await MB.api("GET", `/api/bots/${bot.id}/skills`)).skills || []; } catch { state.skills[bot.id] = []; }
    refresh();
  }
  function skillsHtml(bot) {
    const list = state.skills[bot.id];
    const body = !list ? `<div class="mb-row"><div class="mb-sub">${t("skillsLoading")}</div></div>`
      : list.length ? list.map((s) => `<div class="mb-row pa-skill"><div class="grow"><div class="d-title ell">${esc(s.name)}</div>
          <div class="mb-sub">${esc(s.about || "")}</div><div class="mb-sub">${esc(s.mine ? t("skillMine", { name: bot.name }) : t("skillShared"))}</div></div>
          <button type="button" class="mb-btn sm ghost" data-skill-rm="${esc(s.harness)}/${esc(s.name)}" aria-label="${esc(t("removeX", { name: s.name }))}">${t("remove")}</button></div>`).join("")
      : `<div class="mb-row"><div class="mb-sub">${t("skillsNone")}</div></div>`;
    return `<div class="d-section"><span>${t("skillsH")}</span></div><div class="d-card">${body}</div>`;
  }
  MB.detailsSection({
    id: "skills", order: 62,
    render(box, bot) {
      state.lists.add(box);
      box.innerHTML = skillsHtml(bot);
      if (!state.skills[bot.id]) loadSkills(bot);
      if (!box.dataset.wired) {
        box.dataset.wired = "1";
        box.addEventListener("click", async (e) => {
          const b = e.target.closest("[data-skill-rm]");
          const bt = MB.bot(MB.activeBot());
          if (!b || !bt) return;
          const [harness, ...rest] = b.dataset.skillRm.split("/"), skill = rest.join("/");
          if (!(await MB.confirm({ title: t("removeAsk", { skill }), body: t("removeBody"), ok: t("remove"), danger: true }))) return;
          try { await MB.api("DELETE", `/api/skills/${encodeURIComponent(harness)}/${encodeURIComponent(skill)}`); MB.toast(t("removed", { skill })); await loadSkills(bt); }
          catch (err) { MB.toast(err.message || t("failed"), { kind: "error" }); }
        });
      }
    },
  });

  function refresh() {
    const bt = MB.bot(MB.activeBot());
    if (!bt) return;
    const val = document.querySelector('[data-fold="proactive"] .d-fv');
    if (val) val.textContent = MB.proactiveLabel(bt.id);
    for (const b of [...state.dials]) { if (!b.isConnected) state.dials.delete(b); else paintDial(b, bt); }
    for (const b of [...state.lists]) { if (!b.isConnected) state.lists.delete(b); else b.innerHTML = skillsHtml(bt); }
  }
  MB.on("proactivity", loadDial);
  MB.on("skills", () => { const bt = MB.bot(MB.activeBot()); if (bt) loadSkills(bt); });
  loadDial();

  // ---- The card after a Bot changed a setting with your OK
  const cardHtml = (m) => {
    const c = m.question.settingChange, done = c.state === "undone";
    const text = done ? t(c.key === "dial" ? "undoneDial" : "undone", { label: esc(c.label), from: esc(rawName(c, c.from)) }) : `<b>${esc(doneText(c))}</b>`;
    return `<div class="pa-changed"><span class="grow">${text}</span>${done ? "" : `<button type="button" class="mb-btn sm" data-setting-undo="${c.id}">${t("undo")}</button>`}</div>`;
  };
  MB.card({
    id: "setting-change",
    match: (m) => !!(m.question && m.question.settingChange),
    render: cardHtml,
    onClick: async (e, m) => {
      const b = e.target.closest("[data-setting-undo]");
      if (!b) return;
      b.disabled = true;
      try { await MB.api("POST", `/api/settings/changes/${b.dataset.settingUndo}/undo`); }
      catch (err) { b.disabled = false; MB.toast(err.status === 409 ? t("cantUndo") : (err.message || t("failed")), { kind: "error" }); }
    },
  });

  // ---- A nudge: not a decision. "{Bot} noticed", the line, the why, and one row of small buttons.
  const LABEL = { Useful: "useful", "Not now": "notNow", "Less like this": "lessLike", "Keep it": "keepIt", "Undo it": "undoIt" };
  MB.nudgeLabel = (o) => t(LABEL[o] || o);
  MB.nudgeVerb = (did) => t(did ? "didShort" : "noticedShort");
  const asked = new Set(), offered = new Set(); // offered: tapped in this page, so a reload never asks again
  const lowerLevel = (id) => { const r = rowOf(id); const i = state.data?.levels.findIndex((l) => l.id === r?.level); return r && i > 1 ? state.data.levels[i - 1].id : null; };
  const nudgeHtml = (m) => {
    const q = m.question, b = MB.bot(m.botId), name = q.botName || b?.name || "", did = q.kind === "did", done = q.picked != null;
    const head = did ? t("didOnOwn", { name }) : t("noticed", { name });
    const btns = done ? `<div class="mb-sub pa-said">${esc(t("youSaid", { answer: t(LABEL[q.options[q.picked]] || "", {}) || q.options[q.picked] }))}</div>`
      : `<div class="pa-btns">${q.options.map((o, i) => `<button type="button" class="mb-btn sm" data-nudge-pick="${i}">${esc(t(LABEL[o] || o))}</button>`).join("")}</div>`;
    const to = done && q.options[q.picked] === "Less like this" && offered.has(m.id) && !asked.has(m.id) ? lowerLevel(m.botId) : null;
    const down = to ? `<div class="pa-suggest" role="status"><span>${esc(t("turnDown", { name, to: levelName(to) }))}</span><span class="pa-btns"><button type="button" class="mb-btn sm" data-nudge-down="${esc(to)}">${t("yes")}</button><button type="button" class="mb-btn sm ghost" data-nudge-down="">${t("no")}</button></span></div>` : "";
    return `<div class="pa-nudge"><div class="pa-head">${esc(head)}</div><div class="pa-line">${esc(q.title || "")}</div>${q.detail ? `<div class="mb-sub pa-why">${esc(q.detail)}</div>` : ""}${btns}${down}</div>`;
  };
  MB.card({
    id: "nudge",
    match: (m) => !!(m.question && m.question.nudge),
    render: nudgeHtml,
    onClick: async (e, m) => {
      const pick = e.target.closest("[data-nudge-pick]"), down = e.target.closest("[data-nudge-down]");
      if (pick) {
        pick.disabled = true;
        if (m.question.options[+pick.dataset.nudgePick] === "Less like this") offered.add(m.id);
        try { await MB.api("POST", `/api/bots/${m.botId}/messages`, { text: m.question.options[+pick.dataset.nudgePick], answer: { messageId: m.id, option: +pick.dataset.nudgePick } }); }
        catch (err) { pick.disabled = false; MB.toast(err.message || t("failed"), { kind: "error" }); }
      } else if (down) {
        asked.add(m.id);
        const bt = MB.bot(m.botId);
        if (down.dataset.nudgeDown && bt) await setLevel(bt, down.dataset.nudgeDown);
        e.target.closest(".pa-suggest")?.remove();
      }
    },
  });
})();
