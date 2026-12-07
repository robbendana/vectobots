#!/usr/bin/env node
// A pretend Vercel and a pretend PostHog for the dev server and the end-to-end checks. No real account, no network.
// Prints one line of JSON: {"vercel": <url>, "posthog": <url>, "token": ..., "key": ...}.
// Used with VERCEL_API_URL=<vercel> POSTHOG_API_URL=<posthog> (scripts/e2e.sh sets them).
// Both keep every call they hear: GET <url>/__calls returns them (no sign-in needed), POST <url>/__ready/<deployment> makes a
// deployment "READY", and POST <url>/__reset forgets everything.
const http = require("http");

const TOKEN = "vcp_fake_e2e_token_0123456789abcdef";
const PH_KEY = "phx_fake_e2e_key_0123456789abcdef";
const PH_PROJECT = "4242";

const json = (res, v, code = 200) => { res.writeHead(code, { "Content-Type": "application/json" }); res.end(JSON.stringify(v)); };
const body = (req) => new Promise((ok) => { let b = ""; req.on("data", (c) => (b += c)); req.on("end", () => { try { ok(b ? JSON.parse(b) : null); } catch { ok(null); } }); });

function service(handle) {
  const calls = [];
  const server = http.createServer(async (req, res) => {
    const url = new URL(req.url, "http://x");
    if (url.pathname === "/__calls") return json(res, calls);
    const b = await body(req);
    if (url.pathname === "/__reset") { calls.length = 0; handle.reset?.(); return json(res, { ok: true }); }
    if (url.pathname.startsWith("/__ready/")) { handle.ready?.(url.pathname.slice(9)); return json(res, { ok: true }); }
    const call = { method: req.method, path: url.pathname + url.search, auth: req.headers.authorization || "", body: b };
    calls.push(call);
    const [code, v] = handle.answer(call, url);
    json(res, v, code);
  });
  return new Promise((ok) => server.listen(0, "127.0.0.1", () => ok(`http://127.0.0.1:${server.address().port}`)));
}

let n = 0;
const deps = new Map(); // id -> { state, target }
const vercel = {
  reset() { n = 0; deps.clear(); },
  ready(id) { const d = deps.get(id); if (d) d.state = "READY"; },
  answer(c, url) {
    if (c.auth !== `Bearer ${TOKEN}`) return [403, { error: { message: `Not authorized: ${c.auth}` } }];
    const p = url.pathname;
    if (c.method === "GET" && /^\/v9\/projects\/[^/]+$/.test(p)) {
      const name = decodeURIComponent(p.split("/").pop());
      if (name !== "coaching-site") return [404, { error: { message: "Not found" } }];
      return [200, { id: "prj_fake", name, link: { type: "github", org: "acme-test", repo: "coaching-site", repoId: 7001 } }];
    }
    if (c.method === "POST" && p === "/v13/deployments") {
      n += 1;
      const id = `dpl_fake${n}`;
      const target = (c.body && c.body.target) || "";
      deps.set(id, { state: "QUEUED", target });
      return [200, { id, url: `coaching-site-${n}.vercel.app`, readyState: "QUEUED", target: target || null, projectId: "prj_fake", inspectorUrl: `https://vercel.com/acme-test/coaching-site/${n}` }];
    }
    let m;
    if (c.method === "GET" && (m = /^\/v13\/deployments\/([^/]+)$/.exec(p))) {
      const d = deps.get(m[1]);
      if (!d) return [404, { error: { message: "gone" } }];
      return [200, { id: m[1], url: `coaching-site-${m[1].replace("dpl_fake", "")}.vercel.app`, readyState: d.state, target: d.target || null, projectId: "prj_fake" }];
    }
    if (c.method === "POST" && (m = /^\/v10\/projects\/prj_fake\/promote\/([^/]+)$/.exec(p))) {
      const d = deps.get(m[1]);
      if (!d) return [404, { error: { message: "gone" } }];
      for (const x of deps.values()) if (x.target === "production") x.target = "";
      d.target = "production";
      return [201, {}];
    }
    return [404, { error: { message: "no such pretend route" } }];
  },
};

const posthog = {
  answer(c, url) {
    if (c.auth !== `Bearer ${PH_KEY}`) return [403, { detail: `bad key ${c.auth}` }];
    if (c.method !== "POST" || url.pathname !== `/api/projects/${PH_PROJECT}/query/`) return [404, {}];
    const q = (c.body && c.body.query) || {};
    if (q.kind === "HogQLQuery") {
      if (/count\(DISTINCT person_id\)/.test(q.query)) return [200, { results: [[1234, 800, 150]] }];
      if (/GROUP BY path/.test(q.query)) return [200, { results: [["/", 500], ["/pricing", 120]] }];
      return [400, {}];
    }
    if (q.kind === "FunnelsQuery") {
      return [200, { results: (q.series || []).map((s, i) => ({ name: s.event, order: i, count: Math.floor(1000 / (i + 1)) })) }];
    }
    return [400, {}];
  },
};

(async () => {
  const [v, p] = [await service(vercel), await service(posthog)];
  console.log(JSON.stringify({ vercel: v, posthog: p, token: TOKEN, key: PH_KEY, project: PH_PROJECT }));
})();
