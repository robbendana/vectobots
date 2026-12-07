// Pick a VectoCode project tab or an Under the hood section the way a person does, in either layout:
// the tab buttons when they show (laptop), else the dropdown (phone). Under the hood sections are always in the dropdown.
async function vcTab(page, id) {
  const btn = page.locator(`.vx-tabs [data-tab="${id}"]`);
  if (await btn.isVisible().catch(() => false)) return btn.click();
  const dd = page.locator('[data-vc="tabdd"]');
  if ((await dd.getAttribute("aria-expanded")) !== "true") await dd.click();
  return page.locator(`.vx-tabdd [data-tab="${id}"]`).click();
}
async function hoodPick(page, id) {
  const dd = page.locator("#ch-dd");
  if ((await dd.getAttribute("aria-expanded")) !== "true") await dd.click();
  return page.locator(`#ch-pl-${id}`).click();
}
module.exports = { vcTab, hoodPick };
