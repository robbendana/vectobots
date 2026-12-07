// Two tiny sign-in pages on two ports (two different origins). Every POST body is written to posts.log.
const http = require("http"), fs = require("fs"), path = require("path");
const log = path.join(__dirname, "posts.log");
const page = (who) => `<!doctype html><title>${who}</title><h1>${who} sign in</h1><form method="post" action="/post"><input name="username" type="text" autocomplete="username"><input name="password" type="password" autocomplete="current-password"><button type="submit">Sign in</button></form>`;
for (const [port, who] of [[4311, "SiteA"], [4312, "SiteB"]]) {
  http.createServer((req, res) => {
    if (req.method === "POST") { let b = ""; req.on("data", (d) => (b += d)); req.on("end", () => { fs.appendFileSync(log, `${who} ${req.url} ${b}\n`); res.writeHead(200, { "content-type": "text/html" }); res.end(`<h1>${who} wrong password</h1>` + page(who)); }); return; }
    res.writeHead(200, { "content-type": "text/html" }); res.end(page(who));
  }).listen(port, "127.0.0.1");
}
