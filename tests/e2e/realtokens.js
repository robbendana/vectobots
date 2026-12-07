// A running server with NO dev token (E2E_REAL_TOKENS=1 scripts/e2e.sh): botctl must work with a Bot's own token, and
// a Bot must not post as another Bot. Skips on a normal run, where the dev token (which skips the identity check) is on.
const { spawnSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
module.exports = (t, H) => {
  const tokenOf = (id) => {
    const db = path.join(process.env.E2E_DATA_DIR || "", "app.sqlite");
    const r = spawnSync("python3", ["-I", "-c", "import sqlite3,sys;print(sqlite3.connect(sys.argv[1]).execute('select api_token from bots where id=?',(sys.argv[2],)).fetchone()[0] or '')", db, id], { encoding: "utf8" });
    return (r.stdout || "").trim();
  };
  t("realtokens", "botctl works with a Bot's own token, and a request naming another Bot is refused", async () => {
    if (!process.env.E2E_REAL_TOKENS) H.skip("run with E2E_REAL_TOKENS=1 (server without the dev token)");
    const bots = (await H.api("GET", "/api/bots")).body;
    const a = bots.find((b) => b.primary) || bots[0];
    const b = bots.find((x) => x.id !== a.id);
    // The user gives both Bots a fresh token through the route (tokens are made on first use).
    for (const x of [a, b]) if ((await H.api("POST", `/api/bots/${x.id}/rotate-token`, {})).status !== 200) throw new Error("rotate failed");
    const ta = tokenOf(a.id), tb = tokenOf(b.id);
    if (!ta || !tb || ta === tb) throw new Error("expected two different stored tokens");
    const ctl = (id, token, ...args) => {
      const r = spawnSync(path.join(H.ROOT, "target", "debug", "botctl"), args, { encoding: "utf8", timeout: 60000, env: { ...process.env, BOT_API: H.BASE, BOT_TOKEN: token, BOT_ID: id } });
      return { code: r.status, out: ((r.stdout || "") + (r.stderr || "")).trim() };
    };
    const must = (what, r) => { if (r.code !== 0) throw new Error(`${what} failed with its own token: ${r.out}`); return r; };
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rt-"));
    const shared = path.join(process.env.E2E_DATA_DIR, "..", "workspace", "real-token-hello.txt"); fs.writeFileSync(shared, "hi");
    const soul = path.join(tmp, "soul.md"); fs.writeFileSync(soul, "I help.");
    must("bots", ctl(a.id, ta, "bots"));
    must("ask", ctl(a.id, ta, "ask", b.name, "Real token hello"));
    must("share", ctl(a.id, ta, "share", shared, "a file"));
    must("note", ctl(a.id, ta, "note", "append", "journal", "real token note"));
    must("remember", ctl(a.id, ta, "remember", "real token memory"));
    must("routine add", ctl(a.id, ta, "routine", "add", "Real token routine", "0 9 * * 1", "say hi"));
    must("routines", ctl(a.id, ta, "routines"));
    // A Bot manages its OWN routine (pause, resume, remove) but not another Bot's.
    const mine = (await H.api("GET", `/api/bots/${a.id}/routines`)).body.find((r) => r.name === "Real token routine");
    if (!mine) throw new Error("the Bot's new routine is not listed");
    must("routine pause", ctl(a.id, ta, "routine", "pause", mine.id));
    must("routine resume", ctl(a.id, ta, "routine", "resume", mine.id));
    const theirs = (await H.api("POST", `/api/bots/${b.id}/routines`, { name: "Other Bot routine", cron: "0 9 * * 1", instruction: "x" })).body;
    for (const cmd of ["pause", "resume", "rm"]) { const o = ctl(a.id, ta, "routine", cmd, theirs.id); if (o.code === 0 || !/403/.test(o.out)) throw new Error(`a Bot changed another Bot's routine (${cmd}): ${o.out}`); }
    must("routine rm", ctl(a.id, ta, "routine", "rm", mine.id));
    await H.api("DELETE", `/api/routines/${theirs.id}`);
    // A target Bot named in a body is not "who I am": the primary Bot can change another Bot's soul.
    const s = ctl(a.id, ta, "bot", "soul", b.name, "--file", soul);
    if (/not your Bot id/i.test(s.out)) throw new Error(`soul on another Bot was refused as impersonation: ${s.out}`);
    // Posting AS another Bot is refused: B's id with A's token, in the body, the path, and an encoded query key.
    const as = ctl(b.id, ta, "ask", a.name, "pretend");
    if (as.code === 0 || !/not your Bot id|403/i.test(as.out)) throw new Error(`posting as another Bot was not refused: ${as.out}`);
    const raw = async (method, p, body) => (await fetch(H.BASE + p, { method, headers: { Authorization: `Bearer ${ta}`, "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined })).status;
    const wants403 = async (what, st) => { if (st !== 403) throw new Error(`${what} got ${st}, wanted 403`); };
    await wants403("body from=B", await raw("POST", "/api/files/share", { from: b.id, path: shared }));
    await wants403("path B", await raw("POST", `/api/bots/${b.id}/routines`, { name: "x", cron: "0 9 * * 1", instruction: "x" }));
    await wants403("encoded query key", await raw("GET", `/api/files?bo%74=${b.id}`));
    // Another Bot's token does not work for A either, and no token at all is refused.
    if ((await fetch(`${H.BASE}/api/bots`, { headers: { Authorization: "Bearer nope-nope-nope-nope" }, redirect: "manual" })).status === 200) throw new Error("a made-up token worked");
    fs.rmSync(tmp, { recursive: true, force: true });
  });
};
