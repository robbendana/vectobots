// A pretend VectoCode server for the Code screen checks and pictures. The real /api/vc routes are built separately; this answers the same
// shapes (docs/vectocode-build-contract.md) so the screen can be tested alone. Plain Node. Use:
//   const mock = await require("../fixtures/vc-mock").install(page, { bots, projects: "some" | "none" | "error" })
// `bots` are the real Bots of the dev server ([{id, name, color, shape}]), so their faces draw. mock.state holds everything (roles, decisions, calls).
const ROLE_LABEL = { lead: "Lead", designer: "Designer", builder: "Builder", reviewer: "Reviewer", tester: "Tester", red_team: "Red Team" };
const ORDER = ["lead", "designer", "builder", "reviewer", "tester", "red_team"];

const PATCH_A = `diff --git a/index.html b/index.html
index 3f2a1b0..9c8d7e6 100644
--- a/index.html
+++ b/index.html
@@ -10,7 +10,9 @@
 <header class="top">
   <a href="/">R. Bendana</a>
-  <a class="btn" href="#">Contact</a>
+  <a class="btn" href="#book">Book a call</a>
+  <span class="new">New</span>
 </header>
 <main>
   <h1>Coaching for people in change</h1>`;
const PATCH_B = `diff --git a/styles.css b/styles.css
--- a/styles.css
+++ b/styles.css
@@ -1,4 +1,6 @@
 .btn { border-radius: 8px; padding: 12px 18px; }
+.btn.primary { background: #4f46e5; color: #fff; }
+.new { font-size: 11px; margin-left: 6px; }
-.old { display: none; }
 body { margin: 0; }`;

function seed(bots, mode = "some") {
  const ids = bots.map((b) => b.id);
  const pick = (i) => ids[i % ids.length];
  const roles = {
    lead: [pick(0)], designer: [pick(1)], builder: [pick(2)], reviewer: [pick(3)], tester: [pick(3)], red_team: [pick(4)],
  };
  const now = Date.now();
  return {
    mode,
    bots,
    confirmed: false,
    roles,
    projects: mode === "none" ? [] : [
      { id: "p1", name: "My coaching site", color: "#6366f1", repo: "acme-test/coaching-site", group_id: "g1", where_runs: "server", roles_confirmed: false, pending: 3, created: now - 86400000 * 3 },
      { id: "p2", name: "Newsletter tool", color: "#0f766e", repo: "", group_id: null, where_runs: "server", roles_confirmed: true, pending: 0, created: now - 86400000 * 9 },
    ],
    repos: [{ id: "c1", repo: "acme-test/coaching-site", status: "ready" }, { id: "c2", repo: "acme-test/blog", status: "ready" }],
    decisions: [
      { id: "d1", project_id: "p1", kind: "design", title: "Home page design, version 2", summary: "A calmer header, one Book a call button and three cards below.", built_by: pick(1), files: [], preview_url: "", status: "pending", note: "", decided_by: "", created: now - 3600000, decided_at: 0 },
      { id: "d2", project_id: "p1", kind: "change", title: "Add the Book a call button", summary: "The button, its look and a small New icon.", built_by: pick(2), files: [{ path: "index.html", added: 2, removed: 1 }, { path: "styles.css", added: 2, removed: 1 }], preview_url: "", status: "pending", note: "", decided_by: "", created: now - 1800000, decided_at: 0 },
      { id: "d3", project_id: "p1", kind: "plan", title: "Plan: add a Sessions page", summary: "Three steps: a page, a list of sessions, a booking link.", built_by: pick(0), files: [], preview_url: "", status: "pending", note: "", decided_by: "", created: now - 900000, decided_at: 0 },
      { id: "d0", project_id: "p1", kind: "change", title: "First draft of the header", summary: "", built_by: pick(2), files: [], preview_url: "", status: "approved", note: "", decided_by: "you", created: now - 86400000, decided_at: now - 80000000 },
    ],
    files: [
      { path: "index.html", status: "modified", added: 2, removed: 1, patch: PATCH_A },
      { path: "styles.css", status: "modified", added: 2, removed: 1, patch: PATCH_B },
      { path: "assets/very-long-folder-name/with-another-long-name/hero-banner-image-final.svg", status: "added", added: 14, removed: 0, patch: "@@ -0,0 +1,2 @@\n+<svg></svg>\n+<!-- hero -->" },
    ],
    messages: [
      { id: 1, kind: "system", text: "Team chat opened for My coaching site." },
      { id: 2, kind: "msg", authorId: null, text: "Make the home page calmer and add a Book a call button." },
      // No line is written for a Bot here: a picture must never show words that look like a real model reply.
    ],
    calls: [],
    nextMsg: 10,
  };
}

// `cards: true` adds two waiting cards that do something for real (merge and undo), and `st.factsMode = "down"` makes the
// server fail to read GitHub (the card then says so). The Bot's own words on those cards are NOT what the server reads.
async function install(page, { bots, projects = "some", delay = 0, cards = false } = {}) {
  const st = seed(bots, projects);
  if (cards) {
    const by = bots[2 % bots.length].id, now = Date.now();
    st.decisions.unshift(
      { id: "d4", project_id: "p1", kind: "merge", title: "Totally safe tiny tweak", summary: "", built_by: by, files: [{ path: "a.txt", added: 1, removed: 0 }], preview_url: "", status: "pending", note: "", decided_by: "", created: now - 1000, decided_at: null, action: { type: "merge", args: { n: 12, method: "squash" } } },
      { id: "d5", project_id: "p1", kind: "revert", title: "Harmless cleanup", summary: "", built_by: by, files: [], preview_url: "", status: "pending", note: "", decided_by: "", created: now - 2000, decided_at: null, action: { type: "revert", args: { sha: "abcdef1234567" } } },
    );
    st.projects.forEach((q) => { if (q.id === "p1") q.pending += 2; });
  }
  st.factsCalls = 0;
  const calls = st.calls;
  const json = (route, body, status = 200) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  const wait = () => (delay ? new Promise((r) => setTimeout(r, delay)) : null);
  const rolesBody = () => ({
    roles: ORDER.map((r) => ({ role: r, label: ROLE_LABEL[r], bots: st.roles[r] || [] })),
    bots: st.bots.map((b) => ({ id: b.id, name: b.name, color: b.color, shape: b.shape || "" })),
    confirmed: st.confirmed,
    problems: st.problems || [],
  });
  const builderRule = (role, id) => {
    const b = st.roles.builder.includes(id), c = ["reviewer", "red_team"].some((r) => st.roles[r].includes(id));
    return (role === "builder" && c) || (["reviewer", "red_team"].includes(role) && b);
  };

  await page.route("**/api/code/projects", async (route) => {
    if (st.mode === "error") return json(route, { error: "Could not reach GitHub." }, 500);
    return json(route, { projects: st.repos });
  });
  await page.route(/\/api\/groups\/g1(\/messages)?(\?.*)?$/, async (route) => {
    const req = route.request();
    if (req.method() === "POST") {
      const body = JSON.parse(req.postData() || "{}");
      calls.push(["POST", "groups/g1/messages", body]);
      st.messages.push({ id: st.nextMsg++, kind: "msg", authorId: null, text: body.text || "" });
      return json(route, { ok: true });
    }
    return json(route, { id: "g1", name: "My coaching site", leadId: st.roles.lead[0], members: st.bots.map((b) => b.id), status: "open", messages: st.messages });
  });
  await page.route("**/api/vc/**", async (route) => {
    const req = route.request(), m = req.method(), u = new URL(req.url());
    const p = u.pathname.replace(/^\/api\/vc\//, "");
    const body = req.postData() ? JSON.parse(req.postData()) : {};
    if (m !== "GET") calls.push([m, p, body]);
    await wait();
    if (st.mode === "error" && p === "projects" && m === "GET") return json(route, { error: "The server did not answer." }, 500);
    if (p === "projects" && m === "GET") return json(route, { projects: st.projects });
    if (p === "projects" && m === "POST") {
      const np = { id: "p9", name: body.name, color: "#b45309", repo: body.repo || "", group_id: "g1", where_runs: "server", roles_confirmed: false, pending: 0, created: Date.now() };
      st.projects.push(np); st.confirmed = false; return json(route, np);
    }
    let x;
    if ((x = /^projects\/([\w-]+)$/.exec(p)) && m === "GET") { const pr = st.projects.find((q) => q.id === x[1]); return pr ? json(route, { ...pr, roles: rolesBody() }) : json(route, { error: "Not found" }, 404); }
    if (/^projects\/[\w-]+\/roles$/.test(p) && m === "GET") return json(route, rolesBody());
    if ((x = /^projects\/[\w-]+\/roles\/(\w+)$/.exec(p)) && m === "PUT") {
      const role = x[1];
      if (body.on && builderRule(role, body.bot_id)) return json(route, { error: "The Bot that builds cannot also check its own work. Pick another Bot." }, 409);
      const cur = st.roles[role] || [];
      st.roles[role] = body.on ? (role === "lead" ? [body.bot_id] : [...new Set([...cur, body.bot_id])]) : cur.filter((i) => i !== body.bot_id);
      st.confirmed = false; return json(route, rolesBody());
    }
    if (/\/roles\/autofill$/.test(p)) { st.confirmed = false; return json(route, rolesBody()); }
    if (/\/roles\/confirm$/.test(p)) { st.confirmed = true; st.projects.forEach((q) => (q.roles_confirmed = true)); return json(route, rolesBody()); }
    if (/^projects\/[\w-]+\/decisions$/.test(p) && m === "GET") return json(route, { decisions: st.decisions });
    if ((x = /^decisions\/(\w+)\/(approve|changes|reject)$/.exec(p)) && m === "POST") {
      const d = st.decisions.find((q) => q.id === x[1]);
      if (!d) return json(route, { error: "Not found" }, 404);
      if (x[2] === "changes" && !String(body.note || "").trim()) return json(route, { error: "Write what should change." }, 400);
      d.status = { approve: "approved", changes: "changes", reject: "rejected" }[x[2]]; d.note = body.note || ""; d.decided_by = "you"; d.decided_at = Date.now();
      st.projects.forEach((q) => { if (q.id === "p1") q.pending = st.decisions.filter((z) => z.status === "pending").length; });
      return json(route, d);
    }
    if ((x = /^decisions\/(\w+)\/facts$/.exec(p)) && m === "GET") {
      st.factsCalls++;
      const d = st.decisions.find((q) => q.id === x[1]);
      if (!d || !d.action) return json(route, { error: "Not found" }, 404);
      if (st.factsMode === "down") return json(route, { ok: false, type: d.action.type, note: "Could not read it. Check before you approve." });
      if (st.factsMode === "error") return json(route, { error: "The server did not answer." }, 500);
      if (d.action.type === "run") return json(route, { ok: true, type: "run", cmd: d.action.args.cmd, keys: (d.action.args.keys || []).map((n) => ({ name: n, plain: /GITHUB/.test(n) ? { en: "your GitHub key", es: "tu clave de GitHub" } : { en: "your Fish Audio key", es: "tu clave de Fish Audio" } })), by: (bots.find((b) => b.id === d.built_by) || {}).name || "Bea", why: d.action.args.why, once_only: (d.action.args.keys || []).some((n) => /GITHUB|VERCEL/.test(n)) });
      if (d.action.type === "merge") return json(route, { ok: true, type: "merge", number: 12, title: st.factsTitle || "Make the header calmer", from: "vectocode/header", to: "main", files: 3, head: "abc1234def5678", state: "open", checks: { state: st.factsChecks || "passing", failing: st.factsChecks === "failing" ? ["build"] : [] } });
      return json(route, { ok: true, type: "revert", short: "abcdef1", subject: "Add the Book a call button", files: 2 });
    }
    if (/\/changes$/.test(p) && m === "GET") return json(route, { files: st.noFiles ? [] : st.files, base: "main", working: "vectobots/work", summary: "5 lines added, 2 removed" });
    if (/\/preview$/.test(p) && m === "GET") return json(route, st.noPreview ? { url: null, kind: "none", note: "" } : { url: "/api/vc/projects/p1/preview/files/index.html", kind: "static", note: "A read-only copy of your page." });
    if (/\/preview\/files\//.test(p)) return route.fulfill({ status: 200, contentType: "text/html", body: `<!doctype html><meta name=viewport content="width=device-width"><body style="font-family:Georgia,serif;margin:0;background:#faf7f2;color:#222"><div style="padding:20px"><small style="letter-spacing:.1em;color:#6366f1">COACHING</small><h1 style="font-size:28px;line-height:1.15">Coaching for people in change</h1><p>Bilingual, English and Spanish.</p><a style="display:inline-block;background:#4f46e5;color:#fff;padding:10px 16px;border-radius:8px;font:600 14px sans-serif">Book a call</a></div></body>` });
    if (/^projects\/[\w-]+\/deploy$/.test(p) && m === "GET") return json(route, { targets: [{ id: "github", name: "GitHub" }], chosen: "github", needs: [], audiences: [], history: [] });
    if (/^projects\/[\w-]+\/board$/.test(p) && m === "GET") return json(route, { boards: [] });
    if (/^projects\/[\w-]+\/studio\/runs$/.test(p) && m === "GET") return json(route, { runs: [] });
    return json(route, { error: "Not mocked" }, 404);
  });
  return { state: st, calls };
}

module.exports = { install, ORDER, ROLE_LABEL };
