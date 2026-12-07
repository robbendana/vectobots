// Screenshots + behaviour checks of the setup page with the pre-installed Playwright.
// Run: node tests/plug-and-play/shots.js [outDir]   (opens web/setup/index.html from disk: file://)
"use strict";
const path = require("node:path");
const fs = require("node:fs");
const crypto = require("node:crypto");
const { chromium } = require("playwright");

const root = path.resolve(__dirname, "..", "..");
const out = process.argv[2] || path.join(root, "shots-setup");
fs.mkdirSync(out, { recursive: true });
const page_url = "file://" + path.join(root, "web/setup/index.html");
const S = require(path.join(root, "web/setup/setup.js"));

const CODE = "K7M4-QX92-BHTR-5NAW";
const HASH = crypto.createHash("sha256").update(S.normalizeCode(CODE)).digest("hex");
const CONFIG = {
  releaseUrl: "https://release.example.test/v1", checkpointUrl: "https://checkpoint.example.test",
  installSha256: "a".repeat(64), docsUrl: "https://docs.example.test/advanced", reportUrl: "https://example.test/report", guideDate: "2026-11-22",
};
const NAME = "x7k2q.example.test";
const base = { lang: "en", size: "recommended", company: "hetzner", other: false, code: CODE, hash: HASH, saved: true, installId: "0123456789abcdef0123456789abcdef", address: "" };
const scenarios = {
  "1-size": { step: "size" },
  "2-company": { step: "company" },
  "3-claim": { step: "claim", saved: false },
  "4-create": { step: "create" },
  "5-waiting": { step: "wait" },
  "6-installing": { step: "wait", address: NAME, status: "certificate" },
  "7-ready": { step: "wait", address: NAME, status: "ready" },
  "8-failed": { step: "wait", address: NAME, status: "failed_verify" },
  "9-handover": { step: "handover", address: NAME },
};
// [name, size, pixel ratio, larger text, languages]. "Larger" is the app's 125% text size (the page is all rem).
const views = [
  ["phone", { width: 390, height: 844 }, 2, false, ["en", "es"]], ["laptop", { width: 1280, height: 633 }, 1, false, ["en", "es"]],
  ["phone412", { width: 412, height: 915 }, 2, false, ["en"]], ["phone412-larger", { width: 412, height: 915 }, 2, true, ["en"]],
  ["laptop-larger", { width: 1280, height: 633 }, 1, true, ["en"]],
];

(async () => {
  const browser = await chromium.launch();
  let problems = 0;
  const requested = [];
  for (const lang of ["en", "es"]) for (const [vname, vp, dsf, larger, langs] of views) for (const [sname, sc] of Object.entries(scenarios)) {
    if (!langs.includes(lang)) continue;
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: dsf, hasTouch: vname.startsWith("phone"), colorScheme: "light" });
    const page = await ctx.newPage();
    page.on("request", (r) => { if (!r.url().startsWith("file://") && !r.url().startsWith("data:")) requested.push(r.url()); });
    await page.route("https://x7k2q.example.test/setup-status", (route) => route.fulfill({ status: 200, contentType: "application/json",
      headers: { "access-control-allow-origin": "*" }, body: JSON.stringify({ stage: sc.status || "starting" }) }));
    await page.route("https://checkpoint.example.test/**", (route) => route.fulfill({ status: 404, headers: { "access-control-allow-origin": "*" }, body: "{}" }));
    const state = { ...base, lang, ...sc }; delete state.status;
    await page.addInitScript(([cfg, st]) => { window.VECTO_SETUP_CONFIG = cfg; if (!sessionStorage.getItem("vecto-setup")) sessionStorage.setItem("vecto-setup", JSON.stringify(st)); }, [CONFIG, state]);
    await page.goto(page_url + (sname === "1-size" ? "#lang=" + lang : ""));
    if (larger) await page.addStyleTag({ content: "html{font-size:125%}" });
    await page.waitForTimeout(sc.status ? 700 : 250);
    // Look for sideways scroll, text outside its box and buttons taller or rounder than the style allows.
    const report = await page.evaluate(() => {
      const bad = [];
      const de = document.documentElement;
      if (de.scrollWidth > de.clientWidth + 1) bad.push("sideways scroll " + de.scrollWidth + ">" + de.clientWidth);
      document.querySelectorAll(".btn, .seg button").forEach((b) => {
        const cs = getComputedStyle(b), r = b.getBoundingClientRect();
        if (parseFloat(cs.borderTopLeftRadius) > 8) bad.push("round button " + b.textContent);
        if (r.right > innerWidth + 1) bad.push("button off screen " + b.textContent);
        if (b.scrollWidth > b.clientWidth + 1) bad.push("button text cut " + b.textContent);
      });
      document.querySelectorAll(".card *").forEach((e) => { const r = e.getBoundingClientRect(); if (r.width && r.right > innerWidth + 1) bad.push("overflow " + e.tagName + "." + e.className); });
      return bad;
    });
    if (report.length) { problems++; console.log("PROBLEM", lang, vname, sname, report.slice(0, 4).join(" | ")); }
    await page.screenshot({ path: path.join(out, `${lang}-${vname}-${sname}.png`), fullPage: true });
    await ctx.close();
  }

  // Behaviour: the link piece leaves the address bar, nothing is requested outside, copy text has no code.
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 633 }, permissions: ["clipboard-read", "clipboard-write"] });
  const page = await ctx.newPage();
  const seen = [];
  page.on("request", (r) => { if (!r.url().startsWith("file://") && !r.url().startsWith("data:")) seen.push(r.url()); });
  await page.addInitScript((cfg) => { window.VECTO_SETUP_CONFIG = cfg; }, CONFIG);
  await page.goto(page_url + "#lang=en");
  const urlAfter = page.url();
  const storage0 = await page.evaluate(() => JSON.stringify(sessionStorage) + JSON.stringify(localStorage));
  await page.click("text=Continue");              // size -> company
  await page.click("text=Continue");              // company -> claim
  const shownCode = await page.$$eval(".code span", (els) => els.map((e) => e.textContent).join("-"));
  const nextDisabled = await page.$eval(".btn.primary", (b) => b.disabled);
  await page.check(".check input");               // I saved the code
  await page.click("text=Continue");              // claim -> create
  await page.click("text=Copy setup text");
  const clip = await page.evaluate(() => navigator.clipboard.readText());
  const storage1 = await page.evaluate(() => JSON.stringify(sessionStorage) + JSON.stringify(localStorage));
  const checks = {
    "the # piece is removed from the address bar": !urlAfter.includes("#"),
    "claim code is 4 groups of 4": /^([2-9A-HJKMNP-Z]{4}-){3}[2-9A-HJKMNP-Z]{4}$/.test(shownCode),
    "Continue is locked until 'I saved the code'": nextDisabled === true,
    "copied text has the hash of the shown code": clip.includes("sha256:" + crypto.createHash("sha256").update(S.normalizeCode(shownCode)).digest("hex")),
    "copied text has no claim code": !clip.includes(S.normalizeCode(shownCode)) && !clip.includes(shownCode),
    "no license key in the text or on the page": !/licen[sc]e/i.test(clip) && !/licen[sc]e|licencia/i.test(await page.evaluate(() => document.body.innerText)),
    "no request left the page (offline, no analytics)": seen.length === 0 && requested.filter((u) => !/example\.test/.test(u)).length === 0,
  };
  for (const [k, v] of Object.entries(checks)) { console.log((v ? "ok   - " : "FAIL - ") + k); if (!v) problems++; }
  // The claim code is not kept in browser storage (only its hash is).
  const stored = await page.evaluate(() => JSON.stringify(sessionStorage));
  const c3 = { "claim code is not in browser storage (only its hash)": !stored.includes(shownCode) && !stored.includes(S.normalizeCode(shownCode)) };
  for (const [k, v] of Object.entries(c3)) { console.log((v ? "ok   - " : "FAIL - ") + k); if (!v) problems++; }
  // Helper mode: still no license key in the text.
  await page.click("text=Back"); await page.click("text=Back"); await page.click("text=Back");
  await page.check(".check input");
  await page.click("text=Continue"); await page.click("text=Continue");
  await page.check(".check input"); await page.click("text=Continue");
  await page.click("text=Copy setup text");
  const clip2 = await page.evaluate(() => navigator.clipboard.readText());
  const k2 = !clip2.includes("LICENSE_KEY");
  console.log((k2 ? "ok   - " : "FAIL - ") + "helper mode: no license key in the text"); if (!k2) problems++;
  // The page finds the address the way the REAL checkpoint answers: {name: short label, host: full address}.
  const ctx3 = await browser.newContext({ viewport: { width: 1280, height: 633 } });
  const p3 = await ctx3.newPage();
  const HOST = "x7k2q.customers.example.test";
  await p3.route("https://checkpoint.example.test/v1/lookup/*", (route) => route.fulfill({ status: 200, contentType: "application/json",
    headers: { "access-control-allow-origin": "*" }, body: JSON.stringify({ name: "x7k2q", host: HOST }) }));
  await p3.route("https://" + HOST + "/setup-status", (route) => route.fulfill({ status: 200, contentType: "application/json",
    headers: { "access-control-allow-origin": "*" }, body: JSON.stringify({ stage: "ready" }) }));
  await p3.addInitScript(([cfg, st]) => { window.VECTO_SETUP_CONFIG = cfg; sessionStorage.setItem("vecto-setup", JSON.stringify(st)); }, [CONFIG, { ...base, step: "wait" }]);
  await p3.goto(page_url);
  await p3.waitForSelector("text=Your VectoBots is ready", { timeout: 8000 }).catch(() => {});
  const shown3 = await p3.locator("body").innerText();
  const c4 = { "setup page uses `host` from the lookup (not the short name) and reaches ready": shown3.includes(HOST) && shown3.includes("Your VectoBots is ready") };
  for (const [k, v] of Object.entries(c4)) { console.log((v ? "ok   - " : "FAIL - ") + k); if (!v) problems++; }
  await browser.close();
  console.log(problems ? problems + " problem(s)" : "all checks clean");
  process.exit(problems ? 1 : 0);
})();
