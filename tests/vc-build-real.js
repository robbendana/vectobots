#!/usr/bin/env node
// VectoCode, the Builder really builds: a REAL botd server and the REAL `botctl` command, with the fake Claude Code
// (scripts/fake-claude) standing in for the model. No browser and nothing to install (plain Node).
//
//   cargo build            (once: target/debug/botd and target/debug/botctl)
//   node tests/vc-build-real.js            # port 3171, or PORT=3180 node tests/vc-build-real.js
//
// What it checks, from a request to a change in Changes and Preview:
//   1. The person writes in the project's team chat. The Lead is woken, hands the work to the Builder (a real tag), the
//      Builder is woken, and its script runs `botctl code write` and `botctl code save` (the real command path).
//   2. The file shows in Changes (against main, on the working copy), in Preview, in the runs list and in git (the Bot's
//      name as author). Main did not move.
//   3. The Reviewer, a path that leaves the copy, a key file and a token are all refused through the same command.
// NOT checked here: a real model. The fake Claude does exactly what this script tells it (see "say" below).
const { spawn, spawnSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");

const ROOT = path.resolve(__dirname, "..");
const PORT = process.env.PORT || "3171";
const BASE = `http://127.0.0.1:${PORT}`;
const BOT_TOKEN = "dev-bot-token-0123456789";
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const BOTD = path.join(ROOT, "target", "debug", "botd");
const BOTCTL = path.join(ROOT, "target", "debug", "botctl");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const results = [];
function check(name, ok, detail = "") {
  results.push({ name, ok: !!ok });
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${ok || !detail ? "" : `\n      ${String(detail).split("\n").join("\n      ")}`}`);
}

async function api(method, p, body) {
  const res = await fetch(BASE + p, { method, headers: { Authorization: AUTH, "Content-Type": "application/json" }, body: body === undefined ? undefined : JSON.stringify(body) });
  const text = await res.text();
  let parsed = text;
  try { parsed = JSON.parse(text); } catch {}
  return { status: res.status, ok: res.ok, body: parsed, text };
}
// Runs the real botctl as one Bot, with the text on stdin when given.
function botctl(botId, args, input) {
  const r = spawnSync(BOTCTL, args, { encoding: "utf8", input, timeout: 60000, env: { ...process.env, BOT_API: BASE, BOT_TOKEN, BOT_ID: botId } });
  return { code: r.status, out: ((r.stdout || "") + (r.stderr || "")).trim() };
}
const git = (dir, ...a) => spawnSync("git", a, { cwd: dir, encoding: "utf8" }).stdout.trim();
async function waitFor(fn, what, ms = 40000) {
  const end = Date.now() + ms;
  let v;
  while (Date.now() < end) { try { v = await fn(); if (v) return v; } catch {} await sleep(300); }
  throw new Error(`Timed out waiting for ${what}`);
}

(async () => {
  for (const f of [BOTD, BOTCTL]) if (!fs.existsSync(f)) { console.error(`Missing ${f}. Run: cargo build`); process.exit(2); }
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "vc-build-real."));
  const data = path.join(tmp, "data"), bin = path.join(tmp, "bin");
  for (const d of [data, bin, path.join(tmp, "workspace")]) fs.mkdirSync(d, { recursive: true });
  fs.symlinkSync(path.join(ROOT, "scripts", "fake-claude"), path.join(bin, "claude"));
  fs.writeFileSync(path.join(tmp, "vault.key"), Buffer.from(Array.from({ length: 48 }, (_, i) => (i * 7 + 3) % 256)).toString("base64"));

  // The copy of the repository, as the GitHub screen leaves it: a git folder and a row saying it is ready.
  const gid = "0123456789ab", repo = path.join(data, "code", gid, "repo");
  fs.mkdirSync(repo, { recursive: true });
  const g = (...a) => { const r = spawnSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", ...a], { cwd: repo, encoding: "utf8" }); if (r.status !== 0) throw new Error(`git ${a}: ${r.stderr}`); };
  g("init", "--quiet", "-b", "main");
  fs.writeFileSync(path.join(repo, "index.html"), "<!doctype html><h1>Home</h1>\n");
  g("add", "."); g("commit", "--quiet", "-m", "first");
  const seed = spawnSync("python3", ["-I", "-c", `import sqlite3,sys
c=sqlite3.connect(sys.argv[1])
c.execute("CREATE TABLE projects (id TEXT PRIMARY KEY, name TEXT NOT NULL, repo TEXT NOT NULL, branch TEXT NOT NULL, status TEXT NOT NULL, error TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL)")
c.execute("INSERT INTO projects (id,name,repo,branch,status,created) VALUES (?, 'x', 'rob/site', 'main', 'ready', 1)", (sys.argv[2],))
c.commit()`, path.join(data, "github.sqlite"), gid], { encoding: "utf8" });
  if (seed.status !== 0) { console.error(`Could not seed the repo copy: ${seed.stderr}`); process.exit(2); }

  const log = [];
  const server = spawn(BOTD, [], {
    cwd: tmp, stdio: ["ignore", "pipe", "pipe"],
    env: {
      ...process.env, PATH: `${bin}:${process.env.PATH}`, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", VAULT_KEY_FILE: path.join(tmp, "vault.key"), DATA_DIR: data, WORKSPACE_DIR: path.join(tmp, "workspace"),
      WEB_DIR: path.join(ROOT, "web"), STARTER_BOTS: path.join(ROOT, "deploy", "starter-bots.json"), USER_NAME: "Rob", BOTD_FEED_PICS: "0", BOTD_ASSUME_SIGNED_IN: "1", BOTD_DEV_BOT_TOKEN: BOT_TOKEN, RUN_TIMEOUT_MINUTES: "5", TZ: "America/Mexico_City",
    },
  });
  server.stdout.on("data", (d) => log.push(String(d))); server.stderr.on("data", (d) => log.push(String(d)));
  const stop = () => { try { server.kill("SIGKILL"); } catch {} if (!process.env.KEEP) fs.rmSync(tmp, { recursive: true, force: true }); };
  process.on("exit", stop);

  try {
    await waitFor(async () => (await fetch(`${BASE}/healthz`, { headers: { Authorization: AUTH } })).ok, "the server to start", 30000);

    // A team: four Bots, and a project on the repo copy. Roles are filled by the server (auto-fill).
    for (const name of ["Bea", "Lia", "Rex", "Ray"]) await api("POST", "/api/bots", { name, harness: "claude" });
    const made = await api("POST", "/api/vc/projects", { name: "Real Site", repo: "rob/site" });
    if (!made.ok) throw new Error(`project: ${made.status} ${made.text}`);
    const id = made.body.id;
    const proj = (await api("GET", `/api/vc/projects/${id}`)).body;
    const roles = Object.fromEntries(proj.roles.map((r) => [r.role, r.bots]));
    const names = Object.fromEntries((await api("GET", "/api/bots")).body.map((b) => [b.id, b.name]));
    const builder = roles.builder[0], lead = roles.lead[0], reviewer = roles.reviewer[0];
    check("the project has a team chat, a Lead, a Builder and a Reviewer that is not the Builder", proj.group_id && lead && builder && reviewer && reviewer !== builder, JSON.stringify(roles));
    console.log(`      Lead ${names[lead]}, Builder ${names[builder]}, Reviewer ${names[reviewer]}, project ${id}`);

    // The fake Claude plays the Bots (one scripted turn each; see scripts/fake-claude, "Group chat runs").
    const say = {
      [lead]: [`!tag ${names[builder]} :: Please add a contact page (contact.html)`],
      [builder]: [`!sh printf '%s\\n' '<!doctype html><title>Contact</title><h1>Contact me</h1>' | "$BOTCTL" code write contact.html --project ${id} && "$BOTCTL" code save "Add a contact page" --project ${id}`],
    };
    fs.writeFileSync(path.join(os.tmpdir(), `fake-claude-group-${PORT}.json`), JSON.stringify({ says: say }));
    for (const b of Object.keys(say)) fs.rmSync(path.join(os.tmpdir(), `fake-claude-group-${PORT}.json.${b}.n`), { force: true });

    // 1. The person writes in the team chat.
    const sent = await api("POST", `/api/groups/${proj.group_id}/messages`, { text: "Please add a contact page to the site" });
    check("the person's message in the team chat is accepted and wakes the Lead", sent.ok && sent.body.woken && sent.body.woken[0] === lead, sent.text);

    // 2. The Builder (woken by the Lead's tag) runs the real command; the change appears in Changes.
    let changes;
    try {
      changes = await waitFor(async () => { const c = (await api("GET", `/api/vc/projects/${id}/changes`)).body; return c.files && c.files.some((f) => f.path === "contact.html") ? c : null; }, "contact.html in Changes");
    } catch (e) { check("the Builder's change reaches Changes", false, `${e.message}\n${log.join("").slice(-1500)}`); throw e; }
    const f = changes.files.find((x) => x.path === "contact.html");
    check("Changes shows contact.html as added, on the working copy, against main", f.status === "added" && changes.working === "vectocode-work" && changes.base === "main" && /Contact me/.test(f.patch), JSON.stringify(changes).slice(0, 400));

    // 3. Preview serves it.
    const pv = (await api("GET", `/api/vc/projects/${id}/preview`)).body;
    const page = await fetch(`${BASE}/api/vc/projects/${id}/preview/files/contact.html`, { headers: { Authorization: AUTH } });
    const html = await page.text();
    check("Preview is on and serves the new page", pv.kind === "static" && page.status === 200 && /Contact me/.test(html), `${pv.kind} ${page.status}`);

    // 4. Git, the runs list, the chat.
    check("the copy is on vectocode-work and main did not move", git(repo, "rev-parse", "--abbrev-ref", "HEAD") === "vectocode-work" && git(repo, "rev-list", "--count", "main") === "1");
    check("the commit is by the Builder's name", git(repo, "log", "-1", "--format=%an|%s") === `${names[builder]}|${names[builder]}: Add a contact page`, git(repo, "log", "-1", "--format=%an|%s"));
    const runs = (await api("GET", `/api/vc/projects/${id}/runs/usage`)).body;
    const mine = runs.filter((r) => r.kind === "change");
    check("the runs list says who wrote and who saved", mine.length === 2 && mine.every((r) => r.bot === names[builder]) && mine.some((r) => r.change === "write") && mine.some((r) => r.change === "commit"), JSON.stringify(runs));
    const chat = (await waitFor(async () => { const d = (await api("GET", `/api/groups/${proj.group_id}`)).body; const m = (d.messages || []).filter((x) => /Done: /.test(x.text || "")); return m.length ? m : null; }, "the Builder's line in the team chat", 20000));
    check("the Builder says what it did in the team chat", chat.length >= 1, JSON.stringify(chat).slice(0, 300));

    // 5. The same command, refused for everyone and everything it should refuse.
    const tryit = (bot, args, input) => botctl(bot, args, input);
    let r = tryit(reviewer, ["code", "write", "hack.txt", "--project", id], "x\n");
    check("the Reviewer cannot write (403 in plain words)", r.code !== 0 && /Only this project's Builder/.test(r.out) && !fs.existsSync(path.join(repo, "hack.txt")), r.out);
    r = tryit(reviewer, ["code", "save", "sneak", "--project", id]);
    check("the Reviewer cannot save either", r.code !== 0 && /Only this project's Builder/.test(r.out), r.out);
    r = tryit(builder, ["code", "write", "../escape.txt", "--project", id], "x\n");
    check("a path that leaves the copy is refused", r.code !== 0 && !fs.existsSync(path.join(tmp, "data", "code", gid, "escape.txt")) && !fs.existsSync(path.join(data, "escape.txt")), r.out);
    r = tryit(builder, ["code", "write", ".git/config", "--project", id], "x\n");
    check("the .git folder is refused", r.code !== 0, r.out);
    r = tryit(builder, ["code", "write", ".env", "--project", id], "K=1\n");
    check("a key file is refused", r.code !== 0 && !fs.existsSync(path.join(repo, ".env")), r.out);
    const token = "ghp_abcdefghijklmnop1234";
    r = tryit(builder, ["code", "write", "cfg.js", "--project", id], `const t = "${token}";\n`);
    check("a token in the text is refused and never echoed", r.code !== 0 && !r.out.includes(token) && !fs.existsSync(path.join(repo, "cfg.js")), r.out);
    r = tryit(builder, ["code", "where", "--project", id]);
    check("`botctl code where` tells the Builder the folder and the working copy", r.code === 0 && /You are the Builder/.test(r.out) && r.out.includes(repo) && /vectocode-work/.test(r.out), r.out);
    r = tryit(reviewer, ["code", "where", "--project", id]);
    check("`botctl code where` hides the folder from a Reviewer", r.code === 0 && /not this project's Builder/.test(r.out) && !r.out.includes(repo), r.out);
    // A Bot's own token still cannot use the person's write routes (merge, deploy, files).
    const plain = await fetch(`${BASE}/api/vc/projects/${id}/files/write`, { method: "PUT", headers: { Authorization: `Bearer ${BOT_TOKEN}`, "Content-Type": "application/json" }, body: JSON.stringify({ path: "x.txt", text: "x", base_sha: "" }) });
    check("the person-only file route is still 403 for a Bot", plain.status === 403, String(plain.status));
  } catch (e) {
    check("the run finished without an error", false, e.stack || e.message);
  }
  const bad = results.filter((r) => !r.ok).length;
  console.log(`\n${results.length - bad} passed, ${bad} failed (a fake Claude played the Bots; no real model ran).`);
  stop();
  process.exit(bad ? 1 : 0);
})();
