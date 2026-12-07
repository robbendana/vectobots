#!/usr/bin/env node
// Runs every end-to-end check against a running dev server (see scripts/e2e.sh).
// Usage: E2E_PORT=3112 node tests/e2e/run.js   (E2E_FAST=1 skips the slow checks)
const { chromium } = require("playwright");
const H = require("./helpers");

const tests = [];
const t = (area, name, opts, fn) => {
  if (typeof opts === "function") { fn = opts; opts = {}; }
  tests.push({ area, name, slow: !!opts.slow, fn });
};

// E2E_ONLY=live,artifacts runs only those files.
const ONLY = (process.env.E2E_ONLY || "").split(",").map((x) => x.trim()).filter(Boolean);
// jobs, words, review and fixes run late: their projects put notes in the starter Bots' chats, and the older rooms check expects those chats to hold none. a2 runs after them (its team check makes Bots and a project); essentials last: it needs the whole app.
for (const f of ["chat", "approvals", "pages", "phone", "modules", "rooms", "faces", "jobs", "requests", "words", "review", "artifacts", "live", "boards-flow", "boards", "signin", "fixes", "costs", "a2", "draft-summary", "firstrun", "ai-cards", "huddles", "groups", "flowrules", "today", "finish", "essentials", "search-apps", "profile", "reactions", "chat-polish", "attach", "parity", "library-bar", "newbot", "vault", "reply-links", "push", "quote", "revisions", "edit-retry", "feed", "read-aloud-pieces", "archive", "docs", "recall", "review-deck", "voicetalk", "shell", "github", "freezes", "proactive", "sheets", "export", "local-models", "signedout", "spaces", "boards-pins", "viewers", "library-office", "updates", "bottokens", "realtokens", "brain-tools", "settings-search", "settings-cost", "library-buckets", "chatmenus", "crossbot", "botdelete", "memory-dream-row", "spanish-new", "learn-more", "fixui", "whiteboard", "design", "code", "code-real", "code-walk", "code-ship", "make-real", "pills", "spanish", "journeys", "new-doc", "rail-rows", "slides", "edit-bot", "chat-patch", "limits", "apps-reconnect", "sidebar-patch", "r1-flows", "r5-connectors", "r5-workflows", "r6-bridge", "r7-boardroom-briefing", "r8-memory-playbooks", "r9-studio"]) if (!ONLY.length || ONLY.includes(f)) require(`./${f}`)(t, H);

// For development only: E2E_GREP=<regex> runs the checks whose "area: name" matches. A filtered run never counts as a pass (exit 3).
const GREP = process.env.E2E_GREP ? new RegExp(process.env.E2E_GREP) : null;

// A test machine with a small disk makes the server put "Disk space is low" on the main Bot as an open Today item. The main Bot then
// says "Needs you" for the rest of the run, and while a Bot needs you the left list turns every other Bot's working light off (on purpose,
// so the one that needs you stands out). No check here is about the machine's disk, so that one notice is closed before each check.
const closeDiskNotice = async () => {
  for (const it of (await H.api("GET", "/api/waiting")).body?.open || []) {
    if (it.kind === "alert" && it.title === "Disk space is low") await H.api("POST", `/api/waiting/${it.id}`, { action: "done" });
  }
};

(async () => {
  const browser = await chromium.launch();
  // A fresh dev server looks like a new install, so the first-run flow would cover the app. Every check starts as an owner who has done it; the firstrun checks open it with #firstrun.
  await H.api("PUT", "/api/settings", { first_run_done: "1" }).catch(() => {});
  const rows = [];
  for (const test of tests) {
    const label = `${test.area}: ${test.name}`;
    if (GREP && !GREP.test(label)) continue;
    const t0 = Date.now();
    let status = "pass", note = "", detail = "";
    if (test.slow && H.FAST) { status = "skip"; note = "slow test, E2E_FAST=1"; }
    else {
      await closeDiskNotice().catch(() => {});
      const pages = [];
      const ctx = { browser, newPage: async (size, extra) => { const p = await H.newPage(browser, size, extra); pages.push(p); return p; } };
      try {
        await test.fn(ctx);
        const errs = pages.flatMap((p) => p.errors.map((e) => `[${p.size}] ${e}`));
        if (errs.length) { status = "fail"; note = "browser errors: " + errs.slice(0, 3).join(" | "); }
      } catch (e) {
        if (e instanceof H.Skip) { status = "skip"; note = e.message; }
        else {
          status = "fail"; note = String(e.message || e).split("\n")[0]; if (process.env.E2E_FULL_ERRORS) console.log(String(e.message || e));
          // The first line is the table's note. The rest (a list of what was wrong) is printed under the row so a failure can be read from the log alone.
          const more = String(e.message || e).split("\n").slice(1).join("\n");
          if (more.trim()) detail = more;
          for (const p of pages) { try { await H.shot(p, `FAIL-${test.area}-${test.name.replace(/\W+/g, "-")}`); } catch {} }
        }
      }
      for (const p of pages) await p.closeAll().catch(() => {});
    }
    rows.push({ label, status, note, ms: Date.now() - t0 });
    console.log(`${status.toUpperCase().padEnd(4)}  ${label}${note ? `  - ${note}` : ""}`);
    if (detail) console.log(detail);
  }
  await browser.close();

  const count = (s) => rows.filter((r) => r.status === s).length;
  const w = Math.max(...rows.map((r) => r.label.length));
  const bar = "-".repeat(w + 30);
  console.log("\n" + bar);
  console.log(`${"Check".padEnd(w)}  Result  Time`);
  console.log(bar);
  // The Spanish-texts check (scripts/e2e.sh runs it before the browser) is a row too, so the number and the exit code agree.
  if (process.env.E2E_I18N_FAIL) rows.push({ label: "spanish texts", status: "fail", note: "some English text has no Spanish yet (node scripts/i18n-extract.js lists them)", ms: 0 });
  for (const r of rows) console.log(`${r.label.padEnd(w)}  ${r.status.toUpperCase().padEnd(6)}  ${(r.ms / 1000).toFixed(1)}s${r.status !== "pass" && r.note ? `  ${r.note}` : ""}`);
  console.log(bar);
  console.log(`PASS ${count("pass")}   FAIL ${count("fail")}   SKIP ${count("skip")}   (screenshots: ${H.shotDir})`);
  if (GREP) { console.log(`E2E_GREP was set: ${rows.length} of ${tests.length} checks ran, so this run does not count as a pass.`); process.exit(count("fail") ? 1 : 3); }
  process.exit(count("fail") ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });
