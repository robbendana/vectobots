// The REAL address-service handler (checkpoint/src/app.js, createApp) with its own test fakes (in-memory storage,
// fake DNS, no network), behind a plain local HTTP port, so the installer's parse and PUT lines are proven against
// what the real service answers, not against a hand-written copy of it.
// Usage: node real-checkpoint-server.mjs <port> <logfile>
import http from "node:http";
import fs from "node:fs";
import { makeWorld, DOMAIN } from "../../checkpoint/testlib/fakes.js";

const [port, logFile] = [Number(process.argv[2]), process.argv[3]];
const w = await makeWorld();
const CLIENT = "203.0.114.10"; // the address the "server" appears to come from (a public test address)

http.createServer((req, res) => {
  const chunks = [];
  req.on("data", (c) => chunks.push(c));
  req.on("end", async () => {
    const text = Buffer.concat(chunks).toString("utf8");
    let body;
    try { body = text ? JSON.parse(text) : undefined; } catch { body = undefined; }
    const m = /^Bearer (.+)$/.exec(req.headers.authorization || "");
    const r = await w.call(req.method, req.url, { body, ip: CLIENT, bearer: m ? m[1] : undefined });
    fs.appendFileSync(logFile, JSON.stringify({ method: req.method, path: req.url, body: body ?? null, status: r.status, auth_ok: r.status === 200, real: true }) + "\n");
    res.writeHead(r.status, { "content-type": "application/json" });
    res.end(r.text);
  });
}).listen(port, "127.0.0.1", () => { fs.writeFileSync(logFile + ".ready", DOMAIN); });
