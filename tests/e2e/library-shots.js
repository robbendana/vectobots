#!/usr/bin/env node
// Screenshots the Library. Usage: E2E_PORT=3141 node tests/e2e/library-shots.js <out-dir> <prefix> [--list] [--menu]
//   <prefix>-desktop.png (1920x940), <prefix>-phone.png (390x844), both at 2x.
//   --list adds <prefix>-list-desktop.png; --menu adds <prefix>-menu-phone.png (a tile's actions open).
const { chromium } = require("playwright");
const H = require("./helpers");
const fs = require("fs");
const [out, prefix, ...flags] = process.argv.slice(2);
(async () => {
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const shoot = async (size, file, prep) => {
    const ctx = await browser.newContext({ viewport: size, deviceScaleFactor: 2, httpCredentials: { username: "x", password: "dev" } });
    const page = await ctx.newPage();
    await page.goto(`${H.BASE}/#view=library`);
    await page.waitForSelector(".mbf-lib-row, .mbf-tile", { timeout: 15000 });
    if (prep) await prep(page);
    await page.waitForTimeout(1200);
    await page.screenshot({ path: `${out}/${file}` });
    console.log("wrote", file);
    await ctx.close();
  };
  const desk = { width: 1920, height: 940 }, phone = { width: 390, height: 844 };
  await shoot(desk, `${prefix}-desktop.png`);
  await shoot(phone, `${prefix}-phone.png`);
  if (flags.includes("--list")) await shoot(desk, `${prefix}-list-desktop.png`, async (p) => { await p.locator('[data-layout="list"]').click(); });
  if (flags.includes("--menu")) await shoot(phone, `${prefix}-menu-phone.png`, async (p) => {
    await p.locator(".mbf-tile").first().scrollIntoViewIfNeeded();
    await p.locator(".mbf-tile [data-tile-menu]").first().click();
  });
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
