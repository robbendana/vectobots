#!/usr/bin/env node
// A fake model for the overnight-thinking checks: answers every request with one canned morning note, like the real service would.
// Usage: node scripts/fake-model.js 3254   then start the dev server with MB_DREAM_URL=http://127.0.0.1:3254
const http = require("http");
const port = Number(process.argv[2] || 3254);
let n = 0;
http.createServer((req, res) => {
  req.on("data", () => {});
  req.on("end", () => {
    n += 1;
    const text = `## Connections\nThe launch price and the launch date belong together: set the price before the date is announced (call ${n}).\n\n## Suggested next moves\n1. Decide the founding price this week.\n2. Write the announcement after that.`;
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({ content: [{ type: "text", text }], usage: { input_tokens: 1000, output_tokens: 400 } }));
  });
}).listen(port, "127.0.0.1", () => console.log(`Fake model on ${port}`));
