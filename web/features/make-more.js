// "Make something new": adds Slides and Sheet to the row that make-new.js draws (Doc is its first tile).
// A new deck or sheet is started by you with no Bot; it belongs to the lead Bot, which can edit it afterwards like any file.
// Loaded after make-new.js. If that file is not in the build, nothing here runs.
(() => {
  "use strict";
  const make = (type) => async () => {
    try {
      const r = await MB.api("POST", "/api/artifacts/new-file", { type });
      if (type === "slides") MB.slides?.startEditing?.(r.id);
      MB.review?.open?.(r.id, null, "library");
    } catch (e) { MB.toast?.(e?.message || MB.t("Could not do that"), { kind: "error" }); }
  };
  // Slides, data and whiteboard are hidden for now (Rob, Nov 25): to bring one back, move its line into `tiles`.
  const hiddenTiles = [ // eslint-disable-line no-unused-vars
    { id: "slides", label: "New slides", icon: "ext", create: make("slides") },
    { id: "data", label: "New data", icon: "ext", create: make("data") },
    { id: "whiteboard", label: "New whiteboard", icon: "ext", create: make("whiteboard") },
  ];
  const tiles = [
    { id: "sheet", label: "New sheet", icon: "ext", create: make("sheet") },
  ];
  const add = () => { const m = MB.makeNew; if (!m?.tiles) return false; for (const t of tiles) if (!m.tiles.some((x) => x.id === t.id)) m.tiles.push(t); return true; };
  if (!add()) document.addEventListener("DOMContentLoaded", add, { once: true });
})();
