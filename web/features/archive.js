// MegaBots feature: archive and delete, the same words and steps for group chats, Huddles and Sprints, plus a
// quiet "Archived" page in Settings where they can be brought back or deleted.
//   Archive = tuck it away. Nothing is lost. One tap, with Undo.
//   Delete  = remove it for good. Always asks first and says what stays.
// Costs, Activity and approvals are records: they are never deleted here.
(() => {
  const esc = (x) => MB.esc(x);
  const KIND = {
    group: {
      api: (id) => `/api/groups/${encodeURIComponent(id)}`, noun: "group chat", Noun: "Group chat",
      keep: "The Bots keep what they saved in memory. Costs stay in Costs.",
      archive: { status: "archived" }, back: { status: "active" },
    },
    huddle: {
      api: (id) => `/api/huddles/${encodeURIComponent(id)}`, noun: "Huddle", Noun: "Huddle",
      keep: "The Bots keep what they saved in memory. Costs stay in Costs.",
      archive: { status: "archived" }, back: { status: "active" },
    },
    sprint: {
      api: (id) => `/api/rooms/${encodeURIComponent(id)}`, noun: "sprint", Noun: "Sprint",
      keep: "What it made stays in the Library and Boards. Costs stay in Costs.",
    },
  };

  // Leave a page that is gone: the list on a phone, Today on a laptop.
  const leave = () => {
    if (MB.narrow()) { document.querySelector(".app")?.classList.remove("mobile-main"); location.hash = ""; }
    else MB.openView("waiting");
  };
  const fail = (e) => MB.toast((e && e.message) || "Couldn't do that.", { kind: "error" });

  const R = {
    leave,
    // Archive with Undo. Sprints are archived by closing them (done elsewhere).
    async archive(kind, id, name, { stay } = {}) {
      const k = KIND[kind];
      try { await MB.api("PATCH", k.api(id), k.archive); } catch (e) { return void fail(e); }
      if (!stay) leave();
      const undo = async () => { try { await MB.api("PATCH", k.api(id), k.back); } catch (e) { fail(e); } };
      if (MB.undoToast) MB.undoToast(`Archived ${name}`, undo); else MB.toast(`Archived ${name}.`);
      MB._emit?.({ type: kind === "group" ? "group" : "huddle" });
    },
    async bringBack(kind, id, name) {
      const k = KIND[kind];
      try { await MB.api("PATCH", k.api(id), k.back); } catch (e) { return void fail(e); }
      MB.toast(`${name} is back.`);
    },
    // Ask first, in plain words, then delete for good. Resolves true when it was deleted.
    async remove(kind, id, name, { stay } = {}) {
      const k = KIND[kind];
      const ok = await MB.confirm({ title: `Delete ${name}?`, body: `This removes the ${k.noun} for good. ${k.keep}`, ok: "Delete", danger: true });
      if (!ok) return false;
      try { await MB.api("DELETE", k.api(id)); } catch (e) { fail(e); return false; }
      if (!stay) leave();
      MB.toast(`Deleted ${name}.`);
      return true;
    },
    // A chat's messages, not the Bot: it keeps its memory.
    async clearChat(botId) {
      const b = MB.bot(botId);
      if (!b) return false;
      const ok = await MB.confirm({ title: "Clear this chat?", body: `The messages are removed and ${b.name} starts a fresh conversation. ${b.name} keeps its memory. Costs stay in Costs.`, ok: "Clear chat", danger: true });
      if (!ok) return false;
      try { await MB.api("POST", `/api/bots/${encodeURIComponent(botId)}/clear`); } catch (e) { fail(e); return false; }
      MB.toast("Chat cleared.");
      return true;
    },
  };
  MB.removal = R;

  // ---- Settings page: Archived -----------------------------------------------------------
  async function load() {
    const [g, h, r, ab, db] = await Promise.all([
      MB.api("GET", "/api/groups?archived=1").catch(() => []),
      MB.api("GET", "/api/huddles?archived=1").catch(() => []),
      MB.api("GET", "/api/rooms").catch(() => []),
      MB.api("GET", "/api/bots").catch(() => []),
      MB.api("GET", "/api/bots/trash").catch(() => []),
    ]);
    const ms = (t) => (!t ? 0 : t < 1e12 ? t * 1000 : t);
    const at = (x) => ms(+x.updatedAt || +x.updated || 0);
    const rows = [
      ...(Array.isArray(g) ? g : []).map((x) => ({ kind: "group", id: x.id, name: x.name, at: at(x) })),
      ...(Array.isArray(h) ? h : []).map((x) => ({ kind: "huddle", id: x.id, name: x.name, at: at(x) })),
      ...(Array.isArray(ab) ? ab : []).filter((x) => x.hidden).map((x) => ({ kind: "bot", id: x.id, name: x.name, at: 0 })),
      ...(Array.isArray(db) ? db : []).map((x) => ({ kind: "deleted", id: x.id, name: x.name, at: +x.deletedAt || 0, left: x.daysLeft })),
      ...(Array.isArray(r) ? r : []).filter((x) => x.status === "done").map((x) => ({ kind: "sprint", id: x.id, name: x.name, at: at(x) })),
    ];
    return rows.sort((a, b) => b.at - a.at);
  }
  const rowHtml = (x) => `<div class="mb-row srow ar-row" data-kind="${x.kind}" data-id="${esc(x.id)}">
      <div class="grow"><div class="s-t ell" translate="no">${esc(x.name)}</div><div class="mb-sub">${x.kind === "bot" ? esc(MB.t("Archived Bot")) : x.kind === "deleted" ? esc(MB.t("Deleted Bot · {0} days left", x.left)) : esc(KIND[x.kind].Noun)}${x.kind === "deleted" ? "" : x.at ? ` · ${esc(MB.when ? MB.when(x.at) : "")}` : ""}</div></div>
      <div class="s-acts ar-acts">${x.kind === "sprint" ? `<button type="button" class="mb-btn sm" data-ar="open">Open</button>` : `<button type="button" class="mb-btn sm" data-ar="back">Bring back</button>`}${x.kind === "bot" ? "" : `<button type="button" class="mb-btn danger sm" data-ar="delete">${x.kind === "deleted" ? esc(MB.t("Delete for good")) : "Delete"}</button>`}</div></div>`;

  let wired = false, live = null;
  MB.settingsTab({
    id: "archived", title: "Archived", order: 50, page: "archived",
    words: "archived archive bots deleted bot restore delete deleted group chats huddles sprints closed bring back remove",
    async summary() {
      const n = (await load().catch(() => [])).length;
      return n ? `${n} archived` : "Nothing archived";
    },
    async render(el) {
      el.innerHTML = `<p class="mb-sub">Loading…</p>`;
      const draw = async () => {
        let rows;
        try { rows = await load(); } catch (e) { el.innerHTML = `<p class="st-error">${esc((e && e.message) || "Couldn't load that.")}</p>`; return; }
        el.innerHTML = `<div class="d-card ar-card">${rows.length ? rows.map(rowHtml).join("") : `<div class="mb-row srow"><div class="grow"><div class="s-t">Nothing archived</div></div></div>`}</div>
          <p class="fine"><span>${MB.learn("archive")}</span></p>`;
      };
      el.onclick = async (e) => {
        const b = e.target.closest("[data-ar]"), row = e.target.closest(".ar-row");
        if (!b || !row) return;
        const { kind, id } = row.dataset, name = row.querySelector(".s-t")?.textContent || "it", a = b.dataset.ar;
        if (a === "open") return void MB.rooms?.open?.(id);
        if (kind === "bot" && a === "back") { try { await MB.api("PATCH", `/api/bots/${encodeURIComponent(id)}`, { hidden: false }); MB.toast(MB.t("{0} is back.", name)); } catch (er) { fail(er); } return void draw(); }
        if (kind === "deleted" && a === "back") { try { await MB.api("POST", `/api/bots/trash/${encodeURIComponent(id)}/restore`); MB.toast(MB.t("{0} is back. Its chat was erased; its memory and settings are back, and its routines are paused.", name)); } catch (er) { fail(er); } return void draw(); }
        if (kind === "deleted" && a === "delete") {
          if (await MB.confirm({ title: MB.t("Delete {0} for good?", name), body: MB.t("Its memory and settings are erased. This can't be undone."), ok: MB.t("Delete for good"), danger: true })) { try { await MB.api("DELETE", `/api/bots/trash/${encodeURIComponent(id)}`); } catch (er) { fail(er); } draw(); }
          return;
        }
        if (a === "back") { await R.bringBack(kind, id, name); return void draw(); }
        if (a === "delete") { if (await R.remove(kind, id, name, { stay: true })) draw(); }
      };
      await draw();
      if (!wired) { wired = true; for (const t of ["group", "huddle", "room"]) MB.on?.(t, () => { if (live && live.isConnected) live.draw(); }); }
      live = el; live.draw = draw;
    },
  });
})();
