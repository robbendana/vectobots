// Feature: emoji reactions. Put an emoji on any message; Bots do it too (👀 while one works on what you wrote, ✅ when it's done).
// The chips sit in a small row under the bubble. The server keeps them (PUT /api/messages/:id/reactions) and tells every open window.
(() => {
  "use strict";

  const SET = ["👍", "❤️", "😂", "🎉", "👀", "✅", "🙏"];
  const ICON = `<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="12" r="8"/><path d="M8 14c.8 1.2 1.9 1.8 3 1.8s2.2-.6 3-1.8"/><path d="M9 9.5h.01M13 9.5h.01"/><path d="M19 3v4M17 5h4"/></svg>`;
  const names = (r) => r.by.map((w) => (w === "you" ? "You" : MB.bot(w)?.name || "A Bot"));

  function chipsHtml(m, cls, scope) {
    if (!m.reactions || !m.reactions.length) return "";
    const inline = cls === "bot";
    const chips = m.reactions.map((r) => {
      const mine = r.by.includes("you"), who = names(r).join(", ");
      return `<button type="button" class="react-chip${mine ? " mine" : ""}" data-react="${MB.esc(r.emoji)}" data-for="${m.id}"${scope ? ` data-scope="${MB.esc(scope)}"` : ""} aria-pressed="${mine}" aria-label="${MB.esc(r.emoji)} from ${MB.esc(who)}. ${mine ? "Tap to take yours off" : "Tap to add yours"}" title="${MB.esc(who)}"><span class="re">${MB.esc(r.emoji)}</span>${r.by.length > 1 ? `<span class="rc">${r.by.length}</span>` : ""}</button>`;
    }).join("");
    // Under a Bot reply the chips are the start of the Copy / Read aloud / React row; under yours they are a row of their own.
    return inline ? `<span class="react-row bot" data-react-for="${m.id}">${chips}</span>` : `<div class="react-row ${cls}" data-react-for="${m.id}">${chips}</div>`;
  }

  // Bot replies: the chips go inside the row, right under the bubble. Your messages: a row of their own under the row.
  const api = {
    chips: (m) => (m.role === "bot" && m.text ? chipsHtml(m, "bot") : ""),
    // A group chat message ("groups:<id>"): the same chips, kept by that chat.
    scoped: (m, cls, scope) => chipsHtml(m, cls, scope),
    addButton: () => `<button type="button" class="react-add" aria-label="Add a reaction" title="React">${ICON}</button>`,
  };
  MB.reactions = api;
  MB.messageExtra((m) => (m.role === "user" ? chipsHtml(m, "user") : ""));

  // The picker: one small floating row, closed by a pick, a tap elsewhere, or Escape.
  let picker = null, forId = 0, anchor = null, forScope = "";
  function closePicker() {
    if (picker) picker.remove();
    picker = null;
    if (anchor && document.contains(anchor)) anchor.focus({ preventScroll: true });
    anchor = null;
  }
  function openPicker(id, from, scope = "") {
    const had = picker && forId === id;
    closePicker();
    if (had) return;
    forId = id; anchor = from; forScope = scope;
    picker = document.createElement("div");
    picker.id = "react-picker";
    picker.setAttribute("role", "group");
    picker.setAttribute("aria-label", "Pick a reaction");
    picker.innerHTML = SET.map((e) => `<button type="button" data-pick="${e}" aria-label="React with ${e}">${e}</button>`).join("") + (MB.revisions ? MB.revisions.pickerEdit(id, scope) : "");
    document.body.appendChild(picker);
    const r = from.getBoundingClientRect(), pw = picker.offsetWidth, ph = picker.offsetHeight, vw = document.documentElement.clientWidth;
    const left = Math.min(Math.max(8, r.left + r.width / 2 - pw / 2), vw - pw - 8);
    let top = r.top - ph - 6;
    if (top < 8) top = r.bottom + 6;
    picker.style.left = left + "px";
    picker.style.top = top + "px";
    picker.querySelector("button")?.focus({ preventScroll: true });
  }

  async function toggle(id, emoji, scope = "") {
    try {
      if (scope.startsWith("groups:")) { await MB.api("PUT", `/api/groups/${encodeURIComponent(scope.slice(7))}/messages/${id}/reactions`, { emoji }); return; } // the chat redraws itself
      const res = await MB.api("PUT", `/api/messages/${id}/reactions`, { emoji });
      MB.applyReactions(res.botId, res.messageId, res.reactions);
    } catch (err) {
      MB.toast(err.message || "Couldn't add that reaction.", { kind: "error" });
    }
  }

  document.addEventListener("click", (e) => {
    const pick = e.target.closest("#react-picker [data-pick]");
    if (pick) { const id = forId, sc = forScope; closePicker(); toggle(id, pick.dataset.pick, sc); return; }
    const chip = e.target.closest(".react-chip");
    if (chip) { toggle(+chip.dataset.for, chip.dataset.react, chip.dataset.scope || ""); return; }
    const add = e.target.closest('[data-act="react"], .react-add');
    if (add) { const row = add.closest(".msg-row, .vx-m"); if (row) openPicker(+row.dataset.id, add, row.dataset.scope || ""); return; }
    // On a touch screen there is no hover: tap your own message to react to it.
    const bub = e.target.closest(".msg-row.user > .bubble, .msg-row.user > .gc-col1 > .bubble, .vx-m.mine .vx-bubble");
    if (bub && matchMedia("(hover: none)").matches && !e.target.closest("a, .q-sent-card") && !String(getSelection()).length) {
      openPicker(+bub.closest(".msg-row, .vx-m").dataset.id, bub, bub.closest(".msg-row, .vx-m").dataset.scope || "");
      return;
    }
    if (picker && !e.target.closest("#react-picker")) closePicker();
  });
  document.addEventListener("keydown", (e) => {
    if (!picker) return;
    if (e.key === "Escape") { e.preventDefault(); closePicker(); return; }
    if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      const bs = [...picker.querySelectorAll("button")], i = bs.indexOf(document.activeElement);
      bs[(i + (e.key === "ArrowRight" ? 1 : bs.length - 1)) % bs.length].focus();
      e.preventDefault();
    }
  });
  // A new picture of the chat (a message came, the window resized) closes it, so it never floats over the wrong row.
  window.addEventListener("resize", () => { if (picker) closePicker(); });
  document.addEventListener("scroll", () => { if (picker) closePicker(); }, true);
})();
