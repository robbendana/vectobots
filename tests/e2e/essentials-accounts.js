// Essentials row "Connected accounts as a grid of apps, Google and Slack with their key forms" (docs/ui-redesign-spec.md 0.23).
// Clicks only: Apps opens from the menu, the app grid shows, the Google tile and the Slack tile each open their sheet with the key form
// (client ID, client secret, Save, "How to get it"), and the sheet closes back to the grid. A test server has no encryption key and no app
// keys, so Google and Slack stay in their plain "needs setup" state: their sign-in is checked as present only.
module.exports = async function accounts(r) {
  const { page } = r;
  await r.openApps();
  const apps = page.locator("#apps #atab-accounts");
  await r.need("The grid of apps", apps.locator(".ap-grid").first(), { region: true });
  const tiles = await apps.locator(".ap-tile").count();
  if (tiles < 6) throw new Error(`Apps shows ${tiles} app tiles; the catalogue has more (Google, Notion, Slack, GitHub...)`);
  await r.need("Add by address", apps.locator('[data-open="address"]'));
  for (const [name, key] of [["Google", "new:google"], ["Slack", "new:slack"]]) {
    const tile = apps.locator(`[data-open="${key}"]`).first();
    await r.need(`The ${name} tile`, tile);
    await tile.click();
    const sheet = page.locator(".ap-sheet");
    await sheet.waitFor({ state: "visible", timeout: 8000 });
    // The normal path is the plain "ask your Bot" card; the key form is folded under "Do it by hand".
    await r.need(`${name}'s Connect card`, sheet.locator(".ap-guide"));
    const hand = sheet.locator("details.ap-hand > summary");
    await r.need(`${name}'s "Do it by hand"`, hand);
    await hand.click();
    const form = sheet.locator(`form[data-app="${name.toLowerCase()}"]`);
    await r.need(`${name}'s client ID`, form.locator('input[name="id"]'));
    await r.need(`${name}'s client secret`, form.locator('input[name="secret"]'));
    await r.need(`${name}'s Save`, form.locator("button.primary"));
    await r.need(`${name}'s "How to get it"`, form.locator(".ap-how summary"));
    await r.text(`${name}'s sheet`, sheet.locator(".ap-head"), new RegExp(name));
    r.presence(`${name} sign-in (a test server has no app key, so it stays "Needs setup")`);
    await r.need(`Close on ${name}'s sheet`, sheet.locator("[data-close]"));
    await sheet.locator("[data-close]").click();
    await sheet.waitFor({ state: "detached", timeout: 5000 });
  }
  await r.closeApps();
};
