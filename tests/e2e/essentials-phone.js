// Keep-list row "Phone: install as an app, stay signed in, the bottom bar" (docs/ui-redesign-spec.md 0.23), written by the phone thread.
// Real clicks only: no MB.* calls and no setting the address. Called by essentials.js with its kit, once per size.
const H = require("./helpers");

module.exports = async function phoneRow(r) {
  const { page, phone } = r;

  // Install as an app: the page names its manifest, the manifest is public and has what Chrome needs, and the offline helper is running.
  const href = await page.locator('link[rel="manifest"]').getAttribute("href");
  if (!href) throw new Error("the page names no app manifest");
  const m = await H.api("GET", href, undefined, { noAuth: true });
  if (m.status !== 200) throw new Error(`the app manifest answers ${m.status} without sign-in`);
  const icons = (m.body.icons || []).map((i) => i.sizes);
  if (m.body.display !== "standalone" || !icons.includes("192x192") || !icons.includes("512x512")) throw new Error("the app manifest lacks standalone display or its 192 and 512 icons");
  await H.waitFor(() => page.evaluate(() => navigator.serviceWorker && navigator.serviceWorker.getRegistration().then((x) => !!(x && x.active))), { what: "the app's service worker to run" });

  // Settings > You > This device: the install line and Sign out.
  await r.openSettings("You");
  await r.need("This device: the install line", page.locator("#stab-device").getByText("App", { exact: true }));
  await r.need("This device: Sign out", page.locator("#stab-device [data-signout]"));

  // The bottom bar (phone only): Today, Bots, Library, Boards, More; Costs is a tile under More.
  if (phone) {
    await r.toToday();
    for (const id of ["waiting", "bots", "library", "make", "more"]) await r.need(`the bottom bar's ${id} tab`, page.locator(`#tabbar [data-tab="${id}"]`));
    await r.toBots();
    await r.toLibrary();
    await r.toCosts();
  } else if (await page.locator("#tabbar").isVisible()) throw new Error("the phone's bottom bar shows on a laptop");

  // Stay signed in: sign in once with the form, close the browser, open it again, and the app opens without asking.
  // "The app is open": on a laptop the gear; on a phone the app opens in the main Bot's chat (the bottom bar is behind it), so the
  // chat box counts as well as the bar. (The bar alone was only seen while the start still waited 3 s before it opened the chat.)
  const APP_OPEN = phone ? "#tabbar:visible, #input:visible" : "#settings-btn";
  const browser = page.context().browser();
  const vp = page.viewportSize();
  const first = await browser.newContext({ viewport: vp, isMobile: phone, hasTouch: phone });
  let state;
  try {
    const p = await first.newPage();
    await p.goto(H.BASE + "/");
    await p.locator("#password").fill("dev");
    await p.getByRole("button", { name: "Sign in" }).click();
    await p.locator(APP_OPEN).first().waitFor({ state: "visible", timeout: 15000 });
    state = await first.storageState();
  } finally { await first.close(); }
  const again = await browser.newContext({ viewport: vp, isMobile: phone, hasTouch: phone, storageState: state });
  try {
    const p = await again.newPage();
    await p.goto(H.BASE + "/");
    await p.locator(APP_OPEN).first().waitFor({ state: "visible", timeout: 15000 });
    if (p.url().includes("/login")) throw new Error("reopening the browser asked to sign in again");
  } finally { await again.close(); }
};
