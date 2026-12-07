#!/usr/bin/env node
// A pretend GitHub for the dev server and the end-to-end checks: the App manifest page, the sign-in page, the
// API calls the server makes, and one real git repo to copy. Prints one line of JSON: {"url": ..., "git": ...}.
// Used with GITHUB_WEB_URL=<url> GITHUB_API_URL=<url> GITHUB_GIT_URL=<git> (scripts/e2e.sh sets them).
const http = require("http");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawnSync, execFileSync } = require("child_process");
const crypto = require("crypto");

const root = fs.mkdtempSync(path.join(os.tmpdir(), "fake-github-"));
const git = (cwd, ...a) => execFileSync("git", a, { cwd, env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null" }, stdio: "pipe" });
const bare = path.join(root, "git", "acme-test", "coaching-site.git");
fs.mkdirSync(bare, { recursive: true });
git(bare, "init", "--quiet", "--bare", "-b", "main");
const seed = path.join(root, "seed");
fs.mkdirSync(seed);
git(seed, "init", "--quiet", "-b", "main");
fs.writeFileSync(path.join(seed, "index.html"), "<h1>Coaching site</h1>\n");
git(seed, "add", ".");
git(seed, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "first");
git(seed, "push", "--quiet", bare, "main");

const pem = crypto.generateKeyPairSync("rsa", { modulusLength: 2048 }).privateKey.export({ type: "pkcs1", format: "pem" });
const day = 86400000;
const REPOS = [
  ["coaching-site", false, 0], ["client-notes", true, 3], ["workshop-slides", false, 8], ["booking-widget", true, 30], ["old-blog", false, 800],
].map(([n, priv, d], i) => ({ full_name: `acme-test/${n}`, id: i + 1, private: priv, default_branch: "main", pushed_at: new Date(Date.now() - d * day).toISOString() }));
let manifest = null;

const body = (req) => new Promise((ok) => { let b = ""; req.on("data", (c) => (b += c)); req.on("end", () => ok(b)); });
const json = (res, v, code = 200) => { res.writeHead(code, { "Content-Type": "application/json" }); res.end(JSON.stringify(v)); };
const go = (res, to) => { res.writeHead(302, { Location: to }); res.end(); };

// Pull requests and checks for VectoCode's "Under the hood" (kept in memory, for the one pretend repo).
const now = () => new Date().toISOString();
const prs = [{ number: 1, title: "Add the booking button", body: "A first try.", state: "open", draft: false, merged: false, merged_at: null, mergeable: true, comments: 0, review_comments: 0,
  user: { login: "acme-test" }, head: { ref: "bot/booking-button", sha: "f".repeat(40) }, base: { ref: "main" }, created_at: now(), updated_at: now(), html_url: "https://github.com/acme-test/coaching-site/pull/1" }];
const prComments = [];
function repoApi(req, res, p, payload) {
  const m = /^\/repos\/acme-test\/[^/]+\/(.*)$/.exec(p);
  if (!m) return false;
  const rest = m[1];
  const one = /^pulls\/(\d+)(?:\/(files|comments|merge))?$/.exec(rest);
  if (rest === "pulls" && req.method === "GET") return json(res, prs) || true;
  if (rest === "pulls" && req.method === "POST") {
    const b = JSON.parse(payload || "{}");
    const n = prs.length + 1;
    const pr = { number: n, title: b.title, body: b.body || "", state: "open", draft: false, merged: false, merged_at: null, mergeable: true, comments: 0, review_comments: 0, user: { login: "acme-test" }, head: { ref: b.head, sha: "e".repeat(40) }, base: { ref: b.base }, created_at: now(), updated_at: now(), html_url: `https://github.com/acme-test/coaching-site/pull/${n}` };
    prs.push(pr);
    return json(res, pr, 201) || true;
  }
  if (one) {
    const pr = prs.find((x) => x.number === Number(one[1]));
    if (!pr) return json(res, { message: "Not Found" }, 404) || true;
    if (!one[2]) return json(res, pr) || true;
    if (one[2] === "files") return json(res, [{ filename: "index.html", status: "modified", additions: 1, deletions: 0, patch: "@@ -1 +1,2 @@\n <h1>Coaching site</h1>\n+<a>Book a call</a>" }]) || true;
    if (one[2] === "comments") return json(res, []) || true;
    if (one[2] === "merge" && req.method === "PUT") { pr.state = "closed"; pr.merged = true; pr.merged_at = now(); return json(res, { merged: true, sha: "d".repeat(40), message: "Pull Request successfully merged" }) || true; }
  }
  const c = /^issues\/(\d+)\/comments$/.exec(rest);
  if (c && req.method === "GET") return json(res, prComments.filter((x) => x.n === Number(c[1]))) || true;
  if (c && req.method === "POST") { const x = { n: Number(c[1]), id: prComments.length + 1, user: { login: "acme-test" }, body: JSON.parse(payload || "{}").body, created_at: now() }; prComments.push(x); return json(res, x, 201) || true; }
  if (/^commits\/[^/]+\/check-runs$/.test(rest)) return json(res, { total_count: 1, check_runs: [{ name: "build", status: "completed", conclusion: "success", html_url: "https://github.com/acme-test/coaching-site/actions/runs/1" }] }) || true;
  return false;
}

http.createServer(async (req, res) => {
  const u = new URL(req.url, "http://x");
  const p = u.pathname;
  if (p.startsWith("/repos/")) { const payload = await body(req); if (repoApi(req, res, p, payload)) return; }
  if (req.method === "POST" && p === "/settings/apps/new") {
    const m = new URLSearchParams(await body(req)).get("manifest");
    manifest = JSON.parse(m);
    return go(res, `${manifest.redirect_url}?code=good&state=${u.searchParams.get("state")}`);
  }
  if (p.startsWith("/apps/") && p.endsWith("/installations/new")) return go(res, `${manifest.callback_urls[0]}?code=abc&state=${u.searchParams.get("state")}&installation_id=7&setup_action=install`);
  if (p === "/login/oauth/authorize") return go(res, `${u.searchParams.get("redirect_uri")}?code=abc&state=${u.searchParams.get("state")}`);
  if (/^\/apps\/[^/]+\/installations\/select_target$/.test(p)) { res.writeHead(200, { "Content-Type": "text/html" }); return res.end("<h1>Choose repositories (pretend GitHub)</h1>"); }
  if (p.startsWith("/app-manifests/") && req.method === "POST") return json(res, p.includes("/good/") ? { id: 42, slug: "vectobots-code-test", client_id: "Iv1.fake", client_secret: "fake-secret", pem, name: "VectoBots Code test" } : { message: "Not Found" }, p.includes("/good/") ? 201 : 404);
  if (p === "/login/oauth/access_token") return json(res, { access_token: "ghu_fake", expires_in: 28800, refresh_token: "ghr_fake" });
  if (p === "/user") return json(res, { login: "acme-test", avatar_url: "" });
  if (p === "/user/installations") return json(res, { installations: [{ id: 7 }] });
  if (/^\/user\/installations\/\d+\/repositories$/.test(p)) {
    // A check can add a bare repo under git/acme-test/ (an empty one, say); it shows here while the folder exists.
    let extra = [];
    try { extra = fs.readdirSync(path.join(root, "git", "acme-test")).filter((d) => d.endsWith(".git") && !REPOS.some((r) => r.full_name === "acme-test/" + d.slice(0, -4))).map((d, i) => ({ full_name: "acme-test/" + d.slice(0, -4), id: 100 + i, private: false, default_branch: "main", pushed_at: new Date().toISOString() })); } catch { /* none */ }
    return json(res, { repositories: [...REPOS, ...extra] });
  }
  if (/^\/app\/installations\/\d+\/access_tokens$/.test(p)) return json(res, { token: "ghs_fake" }, 201);
  json(res, { message: "Not Found" }, 404);
}).listen(0, "127.0.0.1", function () {
  const url = `http://127.0.0.1:${this.address().port}`;
  console.log(JSON.stringify({ url, git: `file://${path.join(root, "git")}` }));
});
process.on("SIGTERM", () => { fs.rmSync(root, { recursive: true, force: true }); process.exit(0); });
process.on("SIGINT", () => process.exit(0));
