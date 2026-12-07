#!/usr/bin/env node
// Captures before/after desktop (1280x800) & phone (390x844) screenshots and runs axe-core on after views.
const fs = require("fs");
const http = require("http");
const path = require("path");
const { chromium } = require("playwright");

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".webp": "image/webp",
  ".txt": "text/plain; charset=utf-8",
};

function parseArgs(argv) {
  const out = { entry: "index.html" };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (k === "--before-dir") out.beforeDir = argv[++i];
    else if (k === "--after-dir") out.afterDir = argv[++i];
    else if (k === "--out-dir") out.outDir = argv[++i];
    else if (k === "--entry") out.entry = argv[++i] || "index.html";
  }
  if (!out.beforeDir || !out.afterDir || !out.outDir) {
    throw new Error("Usage: studio-visual-qa.js --before-dir <dir> --after-dir <dir> --out-dir <dir> [--entry index.html]");
  }
  return out;
}

const esc = (s) => String(s || "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

function insideRoot(realRoot, target) {
  if (process.platform === "win32") {
    const a = realRoot.toLowerCase();
    const b = target.toLowerCase();
    return b === a || b.startsWith(a + path.sep.toLowerCase());
  }
  return target === realRoot || target.startsWith(realRoot + path.sep);
}

function hasDotSegment(relPath) {
  return relPath.split(/[\\/]/).some((seg) => seg.startsWith("."));
}

function findEntry(realRoot, preferred) {
  const clean = String(preferred || "index.html").replace(/^\/+/, "");
  const tryRel = (rel) => {
    if (!rel || rel.includes("\\") || rel.includes("\0") || hasDotSegment(rel)) return null;
    const cand = path.resolve(realRoot, rel);
    if (!insideRoot(realRoot, cand)) return null;
    try {
      const real = fs.realpathSync(cand);
      if (insideRoot(realRoot, real) && fs.statSync(real).isFile()) return rel;
    } catch {}
    return null;
  };
  return tryRel(clean) || ["index.html", "public/index.html", "web/index.html", "dist/index.html"].map(tryRel).find(Boolean) || null;
}

function fallbackHtml(root, label) {
  let files = [];
  try { files = fs.readdirSync(root).filter((n) => !n.startsWith(".")).sort().slice(0, 24); } catch {}
  const rows = files.map((f) => `<li><code>${esc(f)}</code></li>`).join("") || "<li>Empty workspace</li>";
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Studio ${esc(label)}</title><style>body{font-family:system-ui,sans-serif;background:#fff;color:#111;margin:0;padding:24px;line-height:1.5}main{max-width:720px;margin:0 auto}h1{font-size:1.25rem;margin:0 0 12px}ul{padding-left:20px}</style></head><body><main><h1>VectoCode Studio (${esc(label)})</h1><p>Static snapshot of repository files.</p><ul>${rows}</ul></main></body></html>`;
}

function startStatic(rootDir, entryName, label) {
  const realRoot = fs.realpathSync(rootDir);
  const entry = findEntry(realRoot, entryName);
  const server = http.createServer((req, res) => {
    let raw = "/";
    try {
      raw = decodeURIComponent((req.url || "/").split("?")[0]);
    } catch {
      res.writeHead(400); return void res.end("Bad request");
    }
    if (raw.includes("\0") || raw.includes("\\")) {
      res.writeHead(403); return void res.end("Forbidden");
    }
    if (!entry && (raw === "/" || raw === "/index.html")) {
      res.writeHead(200, { "Content-Type": "text/html; charset=utf-8", "X-Content-Type-Options": "nosniff", "Cache-Control": "no-store" });
      return void res.end(fallbackHtml(realRoot, label));
    }
    const rel = raw === "/" ? `/${entry}` : raw;
    if (hasDotSegment(rel.replace(/^\/+/, ""))) {
      res.writeHead(403); return void res.end("Forbidden");
    }
    const target = path.resolve(realRoot, "." + rel);
    if (!insideRoot(realRoot, target)) {
      res.writeHead(403); return void res.end("Forbidden");
    }
    let realTarget;
    try { realTarget = fs.realpathSync(target); } catch { res.writeHead(404); return void res.end("Not found"); }
    if (!insideRoot(realRoot, realTarget) || !fs.statSync(realTarget).isFile()) {
      res.writeHead(404); return void res.end("Not found");
    }
    const ext = path.extname(realTarget).toLowerCase();
    res.writeHead(200, { "Content-Type": MIME[ext] || "application/octet-stream", "X-Content-Type-Options": "nosniff", "Cache-Control": "no-store" });
    fs.createReadStream(realTarget).pipe(res);
  });
  return new Promise((resolve, reject) => {
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => resolve({ server, url: `http://127.0.0.1:${server.address().port}/` }));
  });
}

function summarizeAxe(results) {
  const c = { critical: 0, serious: 0, moderate: 0, minor: 0, rules: [] };
  for (const v of results?.violations || []) {
    c[v.impact || "minor"] = (c[v.impact || "minor"] || 0) + 1;
    if (v.impact === "critical" || v.impact === "serious") c.rules.push(`${v.impact}:${v.id}`);
  }
  return c;
}

(async () => {
  const args = parseArgs(process.argv.slice(2));
  fs.mkdirSync(args.outDir, { recursive: true });
  const axePath = require.resolve("axe-core");
  const before = await startStatic(args.beforeDir, args.entry, "Before");
  const after = await startStatic(args.afterDir, args.entry, "After");
  let browser;
  try {
    const launchArgs = typeof process.getuid === "function" && process.getuid() === 0 ? ["--no-sandbox"] : [];
    browser = await chromium.launch({ args: launchArgs });
    const capture = async (url, vp, file, runAxe) => {
      const allowedOrigin = new URL(url).origin;
      const ctx = await browser.newContext({ viewport: vp });
      const page = await ctx.newPage();
      if (typeof page.routeWebSocket === "function") {
        await page.routeWebSocket("**/*", (ws) => ws.close());
      }
      await page.route("**/*", (route) => {
        const u = route.request().url();
        if (u === "about:blank" || u.startsWith("data:")) return route.continue();
        try {
          const parsed = new URL(u);
          if (parsed.origin === allowedOrigin && !parsed.username && !parsed.password) return route.continue();
        } catch {}
        return route.abort();
      });
      await page.goto(url, { waitUntil: "domcontentloaded", timeout: 15000 });
      await page.waitForTimeout(150);
      await page.screenshot({ path: path.join(args.outDir, file) });
      let axe = null;
      if (runAxe) {
        await page.addScriptTag({ path: axePath });
        axe = summarizeAxe(await page.evaluate(async () => window.axe.run(document)));
      }
      await ctx.close();
      return axe;
    };
    const shots = ["before-desktop.png", "after-desktop.png", "before-phone.png", "after-phone.png"];
    await capture(before.url, { width: 1280, height: 800 }, "before-desktop.png", false);
    const axeDesktop = await capture(after.url, { width: 1280, height: 800 }, "after-desktop.png", true);
    await capture(before.url, { width: 390, height: 844 }, "before-phone.png", false);
    const axePhone = await capture(after.url, { width: 390, height: 844 }, "after-phone.png", true);
    const blocking = axeDesktop.critical + axeDesktop.serious + axePhone.critical + axePhone.serious;
    const total = axeDesktop.critical + axeDesktop.serious + axeDesktop.moderate + axeDesktop.minor + axePhone.critical + axePhone.serious + axePhone.moderate + axePhone.minor;
    console.log(JSON.stringify({ ok: true, mode: "playwright", shots, axe: { desktop: axeDesktop, phone: axePhone, blocking, total, passed: blocking === 0 } }));
  } finally {
    if (browser) await browser.close().catch(() => {});
    before.server.close();
    after.server.close();
  }
})().catch((e) => {
  console.error(String(e?.stack || e));
  process.exit(1);
});