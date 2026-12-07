// Steps for the keep-list row "Library tiles, the review gallery, Delete and Trash" (see essentials.js for the kit `r`).
// Real clicks from the Library menu item; no MB.* calls, no address changes, waits on conditions. Runs at both sizes.
// Seeding follows essentials.js: files are sent through the upload API and a review item is published by a Bot through botctl.
const path = require("path");
const H = require("./helpers");

const BASIC = "Basic " + Buffer.from("x:dev").toString("base64");
const EX = path.join(H.ROOT, "docs", "examples", "artifacts");

async function upload(botId, name, text) {
  const res = await fetch(`${H.BASE}/api/bots/${botId}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: Buffer.from(text) });
  if (res.status !== 201) throw new Error(`Could not upload ${name}: ${res.status}`);
}

module.exports = async function libraryTiles(r) {
  try { await steps(r); } catch (e) {
    // A step that fails after a soft check has failed would hide it: say both.
    throw new Error([...r.failures, String(e.message || e).split("\n")[0]].join("; "));
  }
};

async function steps(r) {
  const { page } = r;
  const stamp = `${Date.now() % 1000000}-${r.size}`;
  const doit = r.shared.doit;
  const fileName = `tiles-${stamp}.txt`;
  const title = `Tiles review ${stamp}`;

  // Seed: one file to delete, and one thing the Bot handed in for review. Where the Library has the "To review" row (botctl hand-in), a file is
  // handed in and shows there; in a build with only the "Made for you" strip, a dashboard is published and shows there.
  await upload(doit.id, fileName, "A file for the Library tiles check.\n");
  const local = `tiles-${stamp}`;
  const handIn = /hand-in/.test(H.botctl(doit.id, "help").out);
  if (handIn) await H.sendViaApi(doit.id, `!sh printf '# Tiles check\\n\\nA plain page.\\n' > ./${local}.md && botctl hand-in ./${local}.md --title "${title}" --note "For the tiles check"`);
  else await H.sendViaApi(doit.id, `!sh cp "${path.join(EX, "dashboard-practice.html")}" ./${local}.html && botctl artifact publish --file ./${local}.html --title "${title}" --type dashboard --note "For the tiles check"`);
  await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).some((a) => a.title === title), { timeout: 30000, what: "the review item to be published" });

  // Open the Library from its menu item, reload it so the seeded things are in it.
  await r.toLibrary();
  const q = page.locator("#mbf-q");
  const grid = page.locator(".mbf-lib.grid .mbf-tile");
  const tileOf = (name) => page.locator(".mbf-tile", { hasText: name });

  // 1. Tiles, and the grid / list switch.
  await r.check(async () => {
    await H.waitFor(async () => (await grid.count()) > 0, { timeout: 15000, what: "tiles in the Library" });
    await r.need("a file tile", grid.first());
    const list = await r.need("the List switch", page.locator('[data-layout="list"]'));
    await list.click();
    await H.waitFor(async () => (await page.locator(".mbf-lib.list .mbf-lib-row").count()) > 0 && (await grid.count()) === 0, { what: "the Library to show a list" });
    await (await r.need("the Grid switch", page.locator('[data-layout="grid"]'))).click();
    await H.waitFor(async () => (await grid.count()) > 0 && (await page.locator(".mbf-lib-row").count()) === 0, { what: "the Library to show tiles again" });
  });

  // 2. The Review page: the card Bots made for review opens it. With "Made for you", "All reviews" shows the gallery of them; with the
  // "To review" row, the back button returns to the Library.
  await r.check(async () => {
    const card = await r.need(`the review card for ${title}`, page.locator(".mbf-gcard, .mbf-result .mbf-name", { hasText: title }).first(), { timeout: 20000 });
    await card.click();
    await page.locator(".rv-detail").waitFor({ state: "visible", timeout: 15000 });
    const back = await r.need("the back button of the Review page", page.locator("[data-back]").first());
    const toGallery = /All reviews/.test(await back.innerText());
    await back.click();
    if (toGallery) await r.need(`${title} in the review gallery`, page.locator(".rv-item", { hasText: title }));
    else await q.waitFor({ state: "visible", timeout: 15000 });
    await r.toLibrary(); // back by the menu item
  });

  // 3. Delete with the in-page question, then Undo.
  await q.fill(stamp);
  await H.waitFor(async () => (await tileOf(fileName).count()) === 1, { what: `the tile ${fileName}` });
  const del = async () => {
    await (await r.need("the tile's actions button", tileOf(fileName).locator("[data-tile-menu]"))).click();
    await (await r.need("Delete in the tile's menu", page.locator(".k-pop .k-mi", { hasText: "Delete" }))).click();
    await r.need("the in-page Delete question", page.locator(".mbf-confirm", { hasText: fileName }));
    await (await r.need("the Delete button", page.locator(".mbf-confirm [data-del-yes]"))).click();
    await H.waitFor(async () => (await tileOf(fileName).count()) === 0, { what: "the tile to leave the Library" });
  };
  await del();
  await (await r.need("Undo", page.locator("#toast .mbf-undo"))).click();
  await H.waitFor(async () => (await tileOf(fileName).count()) === 1, { what: "Undo to bring the tile back" });

  // 4. Delete again, find it in the Trash, Restore it.
  await del();
  await page.locator("#toast").waitFor({ state: "hidden", timeout: 15000 }).catch(() => {});
  await (await r.need("the Trash link", page.locator("[data-trash]"))).click();
  const item = page.locator(".mbf-trash-row", { hasText: fileName });
  await r.need(`${fileName} in the Trash`, item, { timeout: 15000 });
  await (await r.need("Restore", item.locator("[data-restore]"))).click();
  await H.waitFor(async () => (await item.count()) === 0, { what: "the file to leave the Trash" });
  await (await r.need("back to the Library", page.locator("[data-back-lib]"))).click();
  await q.waitFor({ state: "visible", timeout: 10000 });
  await q.fill(stamp);
  await H.waitFor(async () => (await tileOf(fileName).count()) === 1, { what: "the restored tile in the Library" });
}
