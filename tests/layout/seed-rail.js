// Tops up a dev server for the thin-strip pictures: exactly 5 Group chats, 3 Huddles and 1 Sprint (run tests/layout/seed.js first for the Bots).
// Usage: E2E_PORT=3196 node tests/layout/seed-rail.js
const H = require("../e2e/helpers");
(async () => {
  const bots = (await H.api("GET", "/api/bots")).body;
  const ids = bots.map((b) => b.id);
  const groups = (await H.api("GET", "/api/groups")).body || [];
  const G = ["Hiring plan for the autumn", "Newsletter ideas", "Quarterly numbers"];
  for (let i = groups.length, k = 0; i < 5; i++, k++) {
    const m = ids.slice(k, k + 2 + k);
    const r = await H.api("POST", "/api/groups", { name: G[k], lead: m[0], members: m });
    if (!r.ok) throw new Error(`group: ${r.status}`);
  }
  const huddles = (await H.api("GET", "/api/huddles")).body || [];
  const T = ["Pick a name for the new workshop", "Is the price right for the first course"];
  for (let i = huddles.length, k = 0; i < 3; i++, k++) {
    const r = await H.api("POST", "/api/huddles", { name: T[k], lead: ids[k + 1], members: ids.slice(k + 1, k + 4) });
    if (!r.ok) throw new Error(`huddle: ${r.status}`);
  }
  const rooms = (await H.api("GET", "/api/rooms")).body || [];
  if (!rooms.length) {
    const r = await H.api("POST", "/api/rooms", { name: "Launch sprint", goal: "Ship the first course", members: ids.slice(0, 3), lead: ids[0], budgetUsd: 3 });
    if (!r.ok) throw new Error(`sprint: ${r.status}`);
  }
  const n = async (p) => ((await H.api("GET", p)).body || []).length;
  console.log("groups", await n("/api/groups"), "huddles", await n("/api/huddles"), "sprints", await n("/api/rooms"));
})().catch((e) => { console.error(e); process.exit(1); });
