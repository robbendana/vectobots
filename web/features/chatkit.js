// MegaBots feature: the parts every chat window shares, so a Bot chat, a group chat, a Huddle and a Sprint look the same.
// MB.chatKit.header(o) draws the top bar the Bot chat uses (.chat-header: the Bot colour wash, a faint poster, faces, name, one status
// line, actions on the right). The message box is MB.attach.composer (attach.js); the bubbles and action rows are the Bot chat's own
// classes (.msg-row, .bubble, .actions); reactions come from reactions.js.
(() => {
  "use strict";
  const { esc } = MB;
  const BACK = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6"/></svg>';

  // o: color, bot (for the poster), faces (html), title, sub (text), subClass (working | needs | idle ...), subExtra (html), actions (html), back (false hides it)
  function header(o) {
    const poster = o.bot && MB.poster ? `<span class="clip" aria-hidden="true"><span class="poster ch-poster">${MB.poster(o.bot, 170)}</span></span>` : "";
    const back = o.back === false ? "" : `<button type="button" class="icon-btn mobile-back" data-mobile-back title="All Bots" aria-label="All Bots">${BACK}</button>`;
    return `${poster}${back}<div class="who-btn static"><span class="ck-faces" role="img" aria-label="${esc(o.facesLabel || "")}">${o.faces || ""}</span>
      <div class="wb"><div class="n"><span class="ell">${esc(o.title)}</span></div><div class="s ${esc(o.subClass || "idle")}"><span class="st">${esc(o.sub || "")}</span>${o.subExtra || ""}</div></div></div>
      <span class="ck-grow"></span>${o.actions || ""}`;
  }
  // Colours the bar like the 1:1 header (the same --c the Bot chat sets).
  const tint = (el, color) => { if (el) el.style.setProperty("--c", color || "#5b9dff"); };

  MB.chatKit = { header, tint };
})();
