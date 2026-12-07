#!/usr/bin/env node
"use strict";

const { spawn } = require("child_process");
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");
const axeSourcePath = require.resolve("axe-core");

const ROOT = path.resolve(__dirname, "..");
const PORT = Number(process.env.E2E_A11Y_PORT || "3113");
const BASE = `http://127.0.0.1:${PORT}`;
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const MAX_PAINT_MS = 2000;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForHealth(child, logPath) {
  const deadline = Date.now() + 180_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null) {
      const log = fs.existsSync(logPath) ? fs.readFileSync(logPath, "utf8") : "";
      throw new Error(`dev-server exited early (${child.exitCode}):\n${log}`);
    }
    try {
      const res = await fetch(`${BASE}/healthz`, { headers: { Authorization: AUTH } });
      if (res.ok) return;
    } catch {}
    await sleep(400);
  }
  const log = fs.existsSync(logPath) ? fs.readFileSync(logPath, "utf8") : "";
  throw new Error(`Timed out waiting for dev-server on ${PORT}:\n${log}`);
}

async function auditViewport(browser, name, viewport, lang = "en", extra = {}) {
  const ctx = await browser.newContext({
    viewport,
    bypassCSP: true,
    extraHTTPHeaders: { Authorization: AUTH },
    ...extra,
  });
  await ctx.addInitScript((l) => {
    try {
      if (l === "es") localStorage.setItem("mb-lang", "es");
      else localStorage.removeItem("mb-lang");
    } catch {}
  }, lang);
  const own = new URL(BASE).origin;
  await ctx.route((u) => /^https?:$/.test(u.protocol) && u.origin !== own, (route) => {
    const headers = { ...route.request().headers() };
    delete headers.authorization;
    route.continue({ headers }).catch(() => {});
  });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.type() === "error" && !/favicon/.test(m.location().url || "")) errors.push(m.text());
  });

  // Warm cache/connection once, then time clean load + first paint.
  await page.goto(BASE + "/", { waitUntil: "load" });
  await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15_000 });

  const t0 = Date.now();
  await page.goto(BASE + "/", { waitUntil: "load" });
  await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15_000 });
  const nav = await page.evaluate(() => {
    const fcp = performance.getEntriesByName("first-contentful-paint")[0]?.startTime;
    const ne = performance.getEntriesByType("navigation")[0];
    const smallTaps = window.innerWidth <= 760
      ? ["#search-btn", "#new-btn"]
          .map((sel) => {
            const el = document.querySelector(sel);
            const r = el && el.getBoundingClientRect();
            return r && r.width > 0 && (r.width < 47 || r.height < 47) ? `${sel}:${Math.round(r.width)}x${Math.round(r.height)}` : null;
          })
          .filter(Boolean)
      : [];
    const hasSaasTabs = typeof MB !== "undefined" && MB.settingsPages().some((p) => ["plan", "seats", "tab-seats", "seatteam", "tab-seatteam"].includes(p.id));
    return {
      fcpMs: typeof fcp === "number" ? Math.round(fcp) : null,
      loadMs: ne ? Math.round(ne.loadEventEnd) : null,
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
      docLang: document.documentElement.lang || "",
      smallTaps,
      hasSaasTabs,
    };
  });
  const elapsedMs = Date.now() - t0;
  const paintMs = nav.fcpMs ?? nav.loadMs ?? elapsedMs;
  const overflow = nav.scrollWidth > nav.innerWidth;

  await page.addScriptTag({ path: axeSourcePath });
  const axe = await page.evaluate(async () => {
    const r = await window.axe.run();
    const counts = { critical: 0, serious: 0, moderate: 0, minor: 0 };
    const rules = [];
    const badDetails = [];
    for (const v of r.violations || []) {
      const imp = v.impact || "minor";
      counts[imp] = (counts[imp] || 0) + v.nodes.length;
      rules.push(`${imp}:${v.id}(${v.nodes.length})`);
      if (imp === "critical" || imp === "serious") {
        for (const n of v.nodes || []) {
          badDetails.push(`${imp}:${v.id}: ${(n.target || []).join(" ")}`);
        }
      }
    }
    return { counts, rules, badDetails };
  });

  await ctx.close();
  return { name, lang, paintMs, elapsedMs, overflow, scrollWidth: nav.scrollWidth, innerWidth: nav.innerWidth, smallTaps: nav.smallTaps, hasSaasTabs: nav.hasSaasTabs, docLang: nav.docLang, axe, errors };
}

(async () => {
  const tmp = fs.mkdtempSync("/tmp/superbot-a11y-");
  const logPath = path.join(tmp, "server.log");
  const logFd = fs.openSync(logPath, "w");
  const child = spawn(path.join(ROOT, "scripts", "dev-server.sh"), [], {
    cwd: ROOT,
    env: { ...process.env, PORT: String(PORT), MB_PUSH_ALLOW_HTTP: "1", CARGO_PROFILE_DEV_DEBUG: process.env.CARGO_PROFILE_DEV_DEBUG || "0" },
    stdio: ["ignore", logFd, logFd],
  });
  let browser;
  try {
    await waitForHealth(child, logPath);
    await fetch(`${BASE}/api/settings`, {
      method: "PUT",
      headers: { Authorization: AUTH, "Content-Type": "application/json" },
      body: JSON.stringify({ first_run_done: "1" }),
    });
    browser = await chromium.launch();
    const results = [
      await auditViewport(browser, "desktop-en", { width: 1280, height: 800 }, "en"),
      await auditViewport(browser, "phone-en", { width: 390, height: 844 }, "en", { hasTouch: true, isMobile: true }),
      await auditViewport(browser, "desktop-es", { width: 1280, height: 800 }, "es"),
      await auditViewport(browser, "phone-es", { width: 390, height: 844 }, "es", { hasTouch: true, isMobile: true }),
    ];
    let failed = false;
    for (const r of results) {
      console.log(
        `A11Y/PERF [${r.name}] paint=${r.paintMs}ms (nav=${r.elapsedMs}ms) overflow=${r.overflow} (${r.scrollWidth}/${r.innerWidth}) axe=${JSON.stringify(r.axe.counts)} rules=${r.axe.rules.join(",") || "none"} errors=${r.errors.length}`
      );
      if (r.paintMs > MAX_PAINT_MS) {
        console.error(`FAIL [${r.name}]: paintMs ${r.paintMs} > ${MAX_PAINT_MS}`);
        failed = true;
      }
      if (r.overflow) {
        console.error(`FAIL [${r.name}]: horizontal overflow ${r.scrollWidth} > ${r.innerWidth}`);
        failed = true;
      }
      if (r.smallTaps.length) {
        console.error(`FAIL [${r.name}]: phone tap target < 47px: ${r.smallTaps.join(", ")}`);
        failed = true;
      }
      if (r.hasSaasTabs) {
        console.error(`FAIL [${r.name}]: parked SaaS settings tabs visible in default build`);
        failed = true;
      }
      if (r.lang === "es" && !r.docLang.startsWith("es")) {
        console.error(`FAIL [${r.name}]: expected es lang attribute, got ${r.docLang}`);
        failed = true;
      }
      if (r.axe.counts.critical > 0 || r.axe.counts.serious > 0) {
        console.error(`FAIL [${r.name}]: ${r.axe.counts.critical} critical / ${r.axe.counts.serious} serious axe violation(s): ${r.axe.badDetails.join(" | ")}`);
        failed = true;
      }
      if (r.errors.length) {
        console.error(`FAIL [${r.name}]: console/page errors: ${r.errors.join(" | ")}`);
        failed = true;
      }
    }
    if (failed) process.exitCode = 1;
  } finally {
    if (browser) await browser.close().catch(() => {});
    child.kill("SIGTERM");
    await sleep(400);
    if (child.exitCode === null) child.kill("SIGKILL");
    try { fs.closeSync(logFd); } catch {}
    if (fs.existsSync(logPath)) {
      const log = fs.readFileSync(logPath, "utf8");
      const m = log.match(/^Dev server: .* Data: (\S+)/m);
      if (m && m[1] && m[1].includes("megabots-dev.")) {
        fs.rmSync(m[1], { recursive: true, force: true });
      }
    }
    fs.rmSync(tmp, { recursive: true, force: true });
  }
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
