// A pretend "Under the hood" server for code-hood.js checks and pictures: the routes of code_hood.rs, shaped as in docs/vectocode-build-contract.md.
//   const hood = await require("../fixtures/vc-hood-mock").install(page, opts)     (a Playwright page or context)
// Answers /api/vc/projects/{id}/(git|prs|checks|logs|files|terminal|runs|previews|deploy)...; anything else falls back to the next handler
// (so it can sit on top of tests/fixtures/vc-mock.js). hood.state holds everything; hood.calls lists every write as [method, path, body].
// opts: empty (every list empty), fail (RegExp of paths that answer 500), slow (ms), blockMerge (text: the server will not merge),
//       staleFile (writes answer 409), noRollback (text: the newest version cannot be rolled back), failCheck (one check fails).
const PATCH = `diff --git a/index.html b/index.html
index 3f2a1b0..9c8d7e6 100644
--- a/index.html
+++ b/index.html
@@ -10,7 +10,9 @@
 <header class="top">
   <a href="/">R. Bendana</a>
-  <a class="btn" href="#">Contact</a>
+  <a class="btn" href="#book">Book a call</a>
+  <span class="new">New</span>
 </header>`;
const PATCH2 = `diff --git a/styles.css b/styles.css
--- a/styles.css
+++ b/styles.css
@@ -1,4 +1,5 @@
 .btn { border-radius: 8px; padding: 12px 18px; }
+.btn.primary { background: #4f46e5; color: #fff; }
-.old { display: none; }`;

function seed(o) {
  const now = Date.now(), e = !!o.empty;
  return {
    opts: o,
    branches: e ? [] : [
      { name: "vectobots/work", current: true, ahead: 3, behind: 0, last_commit: { sha: "a1b2c3d4e5", subject: "Add the Book a call button", date: now - 3600000 } },
      { name: "main", current: false, ahead: 0, behind: 3, last_commit: { sha: "9f8e7d6c5b", subject: "First draft of the header", date: now - 86400000 * 2 } },
      { name: "experiment/a-very-long-branch-name-for-the-new-hero-section", current: false, ahead: 1, behind: 3, last_commit: { sha: "0a1b2c3d4e", subject: "Try a darker hero", date: now - 86400000 } },
    ],
    log: e ? [] : [
      { sha: "a1b2c3d4e5f6", short: "a1b2c3d", author: "Forge", date: now - 3600000, subject: "Add the Book a call button" },
      { sha: "b2c3d4e5f6a1", short: "b2c3d4e", author: "Pixel", date: now - 7200000, subject: "Calmer header and three cards" },
      { sha: "9f8e7d6c5b4a", short: "9f8e7d6", author: "Rob", date: now - 86400000 * 2, subject: "First draft of the header, with a subject line that is long enough to wrap onto a second line" },
    ],
    prs: e ? [] : [
      { number: 12, title: "Add the Book a call button", author: "b3", preview: { url: "https://coaching-site-git-work.vercel.app", source: "deployment", note: "" }, head: "vectobots/work", base: "main", state: "open", checks: { state: "success", summary: "3 of 3 checks passed" }, can_merge: !o.blockMerge, merge_reason: o.blockMerge || "", mergeable: true, body: "A calmer header, one Book a call button and a small New label.", files: [{ path: "index.html", status: "modified", added: 2, removed: 1, patch: PATCH }, { path: "styles.css", status: "modified", added: 1, removed: 1, patch: PATCH2 }], comments: [{ id: 1, author: "b4", body: "Looks right to me. The button text is clear.", created: now - 1800000 }], created: now - 3600000 },
      { number: 11, title: "Fix the footer link", author: "b3", preview: { url: null, note: "No preview yet." }, head: "fix/footer", base: "main", state: "closed", checks: { state: "failure" }, can_merge: false, files: [], comments: [], created: now - 86400000 * 3 },
    ],
    checks: e ? [] : [{ name: "build", state: "success", link: "https://github.com/acme-test/coaching-site/actions/runs/1" }, { name: "lint", state: "success", link: "https://github.com/acme-test/coaching-site/actions/runs/2" }, { name: "accessibility-and-visual-regression-suite", state: o.failCheck ? "failure" : "pending", link: "" }],
    logs: { build: e ? [] : ["$ npm install", "added 212 packages in 8s", "$ npm run build", "built in 1.4s", "token used: ghp_AbCdEf1234567890XYZ", "deploy ok"], run: e ? [] : ["10:02 Forge started a task: Add the Book a call button", "10:03 Forge edited index.html", "10:04 Scout reviewed index.html: 1 note", "10:05 task finished"] },
    tree: { "": [{ name: "assets", type: "dir" }, { name: "docs", type: "dir" }, { name: "index.html", type: "file", size: 1480 }, { name: "styles.css", type: "file", size: 620 }, { name: "logo.png", type: "file", size: 8800 }], assets: [{ name: "hero-banner-image-final-version-two.svg", type: "file", size: 320 }], docs: [] },
    texts: { "index.html": '<!doctype html>\n<html lang="en">\n<header class="top">\n  <a href="/">R. Bendana</a>\n  <a class="btn" href="#book">Book a call</a>\n</header>\n<main>\n  <h1>Coaching for people in change</h1>\n</main>\n', "styles.css": ".btn { border-radius: 8px; padding: 12px 18px; }\n" },
    terminal: e ? [] : [{ cmd: "git status", exit_code: 0, at: now - 600000 }, { cmd: "npm test", exit_code: 1, at: now - 900000 }],
    deploy: e ? [] : [
      { id: "h2", target: "github", status: "done", url: "https://github.com/acme-test/coaching-site/tree/deploy-2", created: now - 3600000, can_rollback: !o.noRollback, rollback_reason: o.noRollback || "" },
      { id: "h1", target: "github", status: "done", url: "", created: now - 86400000 * 2, can_rollback: true },
    ],
    previews: e ? [] : [{ id: "v1", label: "Book a call button", url: "https://preview.example.com/acme-test/abc123", created: now - 3600000 }],
    runs: e ? [] : [{ id: "r1", bot: "b3", started: now - 7200000, finished: now - 7000000, cost: 1.42, tokens: 48200 }, { id: "r2", bot: "b2", started: now - 90000000, finished: now - 89000000, cost: 0.86, tokens: 21900 }, { id: "r3", bot: "b4", started: now - 600000, finished: 0, cost: 0.12, tokens: 3100 }],
    calls: [],
  };
}

// MOCKUP ONLY: a pretend live terminal. Replaces WebSocket in the page: it says "ready", prints "$ ls" and its answer, and answers what is typed.
// Turn it on with opts.liveTerminal (the page then shows a working "Live" terminal after Start terminal is tapped).
function fakeLiveSocket() {
  const dec = new TextDecoder(), enc = new TextEncoder();
  const ANSWER = { ls: "index.html  README.md", pwd: "/work/coaching-site", "git status": "On branch vectobots/work\nnothing to commit, working tree clean" };
  window.WebSocket = class {
    constructor(url) {
      this.url = url; this.readyState = 0; this.binaryType = "arraybuffer";
      setTimeout(() => { this.readyState = 1; if (this.onopen) this.onopen({}); this._m(JSON.stringify({ type: "ready" })); this._o("$ ls\r\nindex.html  README.md\r\n$ "); }, 80);
    }
    _m(d) { if (this.onmessage) this.onmessage({ data: d }); }
    _o(text) { if (this.onmessage) this.onmessage({ data: enc.encode(text).buffer }); }
    send(d) {
      const s = typeof d === "string" ? d : dec.decode(d);
      if (s.startsWith("{")) return;
      if (s === "\x03") return void this._o("^C\r\n$ ");
      if (s.endsWith("\r")) { const c = s.slice(0, -1).trim(); this._o(`${c}\r\n${c in ANSWER ? ANSWER[c].replace(/\n/g, "\r\n") + "\r\n" : c ? "command not found: " + c + "\r\n" : ""}$ `); }
    }
    close() { this.readyState = 3; }
  };
}

async function install(target, o = {}) {
  if (o.liveTerminal && target.addInitScript) await target.addInitScript(fakeLiveSocket);
  const st = seed(o), calls = st.calls;
  const json = (route, body, status = 200) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  await target.route(/\/api\/vc\/projects\/[\w-]+\/(git|prs|checks|logs|files|terminal|runs|previews|deploy)(\/|\?|$)/, async (route) => {
    const req = route.request(), m = req.method(), u = new URL(req.url());
    const p = u.pathname.replace(/^\/api\/vc\/projects\/[\w-]+\//, ""), qs = u.searchParams;
    let body = {}; try { body = req.postDataJSON() || {}; } catch { /* no body */ }
    if (m !== "GET") calls.push([m, p, body]);
    if (o.slow) await new Promise((r) => setTimeout(r, o.slow));
    if (o.fail && o.fail.test(p)) return json(route, { error: "The server could not do that. Try again." }, 500);
    let x;
    if (p === "git/branches") return json(route, { branches: st.branches });
    if (p === "git/log") return json(route, { commits: st.log });
    if ((x = /^git\/commit\/(\w+)$/.exec(p))) return json(route, { sha: x[1], files: [{ path: "index.html", status: "modified", added: 2, removed: 1, patch: PATCH }] });
    if (p === "git/branch" && m === "POST") { st.branches.push({ name: body.name, current: false, ahead: 0, behind: 0, last_commit: null }); return json(route, { ok: true }); }
    if (p === "git/revert" && m === "POST") { st.log.unshift({ sha: "c3d4e5f6a1b2", short: "c3d4e5f", author: "You", date: Date.now(), subject: `Revert "${st.log[0].subject}"` }); return json(route, { ok: true }); }
    if (p === "prs" && m === "GET") { const s = qs.get("state") || "open"; return json(route, { prs: st.prs.filter((r) => s === "all" || (s === "open") === (r.state === "open")) }); }
    if (p === "prs" && m === "POST") { st.prs.unshift({ number: 13, title: body.title, author: "", head: body.head, base: body.base, state: "open", checks: { state: "pending" }, can_merge: true, mergeable: true, body: body.body, files: [], comments: [] }); return json(route, { number: 13 }); }
    if ((x = /^prs\/(\d+)$/.exec(p))) { const r = st.prs.find((z) => z.number === +x[1]); return r ? json(route, r) : json(route, { error: "Not found" }, 404); }
    if ((x = /^prs\/(\d+)\/comment$/.exec(p))) { st.prs.find((z) => z.number === +x[1]).comments.push({ id: 9, author: "", body: body.body, created: Date.now() }); return json(route, { ok: true }); }
    if ((x = /^prs\/(\d+)\/merge$/.exec(p))) {
      const r = st.prs.find((z) => z.number === +x[1]);
      if (body.confirm !== r.number) return json(route, { error: "Confirm the number of the proposal." }, 400);
      if (o.blockMerge && !body.override) return json(route, { error: o.blockMerge }, 409);
      r.state = "merged"; return json(route, { ok: true });
    }
    if (p === "checks") return json(route, { ref: "vectobots/work", checks: st.checks });
    if (p === "logs") return json(route, { lines: st.logs[qs.get("kind") === "run" ? "run" : "build"] });
    if (p === "files/tree") { const d = qs.get("path") || ""; return st.tree[d] ? json(route, { path: d, entries: st.tree[d] }) : json(route, { error: "Folder not found." }, 404); }
    if (p === "files/read") { const f = qs.get("path"); if (f === "logo.png") return json(route, { path: f, binary: true, note: "This is a picture, not text." }); return f in st.texts ? json(route, { path: f, text: st.texts[f], sha: "sha-" + st.texts[f].length }) : json(route, { error: "File not found." }, 404); }
    if (p === "files/write" && m === "PUT") { if (o.staleFile) return json(route, { error: "This file changed. Reload it." }, 409); st.texts[body.path] = body.text; return json(route, { ok: true, sha: "sha-" + body.text.length }); }
    if (p === "terminal/run" && m === "POST") { st.terminal.unshift({ cmd: body.cmd, exit_code: 0, at: Date.now() }); return json(route, { output: body.cmd === "git status" ? "On branch vectobots/work\nnothing to commit, working tree clean" : `ran: ${body.cmd}`, exit_code: /fail/.test(body.cmd) ? 2 : 0, note: "Network access is None for this project; commands cannot reach the internet." }); }
    if (p === "terminal/live") return json(route, { live: false });
    if (p === "terminal/stop" && m === "POST") return json(route, { ok: true });
    if (p === "terminal/history") return json(route, { history: st.terminal });
    if (p === "runs/usage") return json(route, st.runs);
    if (p === "previews") return json(route, { previews: st.previews });
    if (p === "deploy" && m === "GET") return json(route, { targets: [], chosen: "github", history: st.deploy, needs: [] });
    if (p === "deploy/rollback" && m === "POST") { st.deploy.unshift({ id: "h9", target: "github", status: "done", url: "", created: Date.now(), can_rollback: true }); return json(route, { ok: true, note: "Pushed the branch rollback-h2 to GitHub." }); }
    return route.fallback();
  });
  return { state: st, calls };
}
module.exports = { install };
