// "Make something new": one list of things Rob can start himself, with no Bot work needed.
// The + menu (chatmenu.js) and the Library header (files.js) draw their rows from MB.makeNew.tiles when they are clicked,
// so a file that loads later (Slides, Sheet, Whiteboard) just pushes a tile:
//   MB.makeNew.tiles.push({ id: "sheet", label: "New sheet", icon: "csv", create: () => ... });
// label is English; MB.t turns it into Spanish through web/i18n/es.js.
(() => {
  "use strict";
  const tiles = [{ id: "doc", label: "New doc", icon: "ext", create: () => MB.newDoc?.() }];
  // Only New doc and New sheet are offered (Rob, Nov 25). Slides, data and whiteboard buttons are hidden, not deleted: see make-more.js.
  const HIDDEN = false;
  MB.makeNew = {
    hidden: HIDDEN,
    tiles,
    // Rows for a menu: [{ label, attrs, onClick }]
    items: () => HIDDEN ? [] : tiles.map((x) => ({ label: MB.t(x.label), attrs: `data-new="${x.id}"`, onClick: () => x.create() })),
    // The small menu of every tile, under a button (the Library header).
    open(anchor) { MB.menu(anchor, MB.makeNew.items().map((i) => ({ ...i, attrs: i.attrs.replace("data-new", "data-make")})), { label: MB.t("New") }); },
  };
})();
