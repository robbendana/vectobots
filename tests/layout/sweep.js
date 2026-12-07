// Sweeps screens at the phone (412x915) and laptop (1280x633), three text sizes, light and dark, and lists layout faults.
// Usage: E2E_PORT=3142 [SWEEP_OUT=dir] [SWEEP_ONLY=group,home] [SWEEP_SIZES=ph,lap] [SWEEP_TEXT=mockup,large,larger] [SWEEP_THEMES=light,dark] [SWEEP_SHOTS=1] [SWEEP_LANG=es] node tests/layout/sweep.js
const fs = require("fs");
const path = require("path");
const { chromium } = require("playwright");
const H = require("../e2e/helpers");
const detect = require("./detect");
const screens = require("./screens");
try { require("child_process").execFileSync("node", [path.join(__dirname, "no-pills-grep.js")], { stdio: "inherit" }); } catch { console.log("no-pills-grep failed (see above); the sweep goes on"); }
const OUT = process.env.SWEEP_OUT || "/tmp/sweep";
fs.mkdirSync(OUT, { recursive: true });
const pick = (k, all) => (process.env[k] ? process.env[k].split(",") : all);
const SIZES = pick("SWEEP_SIZES", ["ph", "lap"]), TEXTS = pick("SWEEP_TEXT", ["mockup", "large", "larger"]), THEMES = pick("SWEEP_THEMES", ["light", "dark"]);
const ONLY = process.env.SWEEP_ONLY ? process.env.SWEEP_ONLY.split(",") : null;
(async () => {
  const br = await chromium.launch();
  const rows = [];
  for (const size of SIZES) for (const text of TEXTS) for (const theme of THEMES) {
    const phone = size === "ph";
    const p = await H.newPage(br, phone ? "phone" : "laptop", { viewport: phone ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: 1, serviceWorkers: "block" });
    await p.addInitScript(([t, th, lang]) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", th); if (lang) localStorage.setItem("mb-lang", lang); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, [text, theme, process.env.SWEEP_LANG || ""]);
    const ctx = { page: p, H, phone, size };
    for (const sc of screens) {
      if (ONLY && !ONLY.some((k) => sc.id.startsWith(k))) continue;
      if (sc.only && sc.only !== size) continue;
      const tag = `${sc.id}__${size}-${text}-${theme}`;
      try {
        await H.openApp(p); await p.waitForTimeout(400);
        await sc.go(ctx); await p.waitForTimeout(sc.wait ?? 500);
        if (process.env.SWEEP_SHOTS) await p.screenshot({ path: `${OUT}/${tag}__base.png` });
        const OPT = { scope: sc.scope || null, ignore: require("./ignore") };
        const issues = await p.evaluate(detect, OPT);
        for (const s of sc.states || []) { await s.go(ctx); await p.waitForTimeout(350); issues.push(...(await p.evaluate(detect, OPT)).map((i) => ({ ...i, state: s.id }))); if (process.env.SWEEP_SHOTS) await p.screenshot({ path: `${OUT}/${tag}__${s.id}.png` }); }
        if (process.env.SWEEP_SHOTS) await p.screenshot({ path: `${OUT}/${tag}.png` });
        rows.push({ tag, screen: sc.id, size, text, theme, issues });
        if (issues.length) console.log(`${tag}: ${issues.length}`);
      } catch (e) { rows.push({ tag, screen: sc.id, size, text, theme, error: String(e.message).split("\n")[0], issues: [] }); console.log(`${tag}: ERROR ${String(e.message).split("\n")[0]}`); }
    }
    await p.context().close();
  }
  await br.close();
  fs.writeFileSync(`${OUT}/report.json`, JSON.stringify(rows, null, 1));
  // group identical faults across sizes
  const by = new Map();
  for (const r of rows) for (const i of r.issues) { const k = `${r.screen} | ${i.kind} | ${i.el} | ${i.what.replace(/\d+/g, "#")}`; (by.get(k) || by.set(k, []).get(k)).push(`${r.size}-${r.text}-${r.theme}`); }
  const lines = [...by.entries()].map(([k, v]) => `${k}  [${v.length}: ${[...new Set(v.map((x) => x.split("-")[0] + "-" + x.split("-")[1]))].join(" ")}]`).sort();
  fs.writeFileSync(`${OUT}/report.txt`, lines.join("\n") + "\n");
  console.log(`${rows.length} screen runs, ${by.size} distinct faults, errors: ${rows.filter((r) => r.error).length}. See ${OUT}/report.txt`);
})();
