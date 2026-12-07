// Fills a running dev server with crowded, real-looking content for the layout sweep:
// 8 Bots with long names, a Group chat of 8 and one of 4 with long lines, a Huddle, working Bots.
// Usage: E2E_PORT=3142 node tests/layout/seed.js
const H = require("../e2e/helpers");
const NAMES = ["Anchor", "Scout", "Muse",
  ["Research Librarian", "#14b8a6", "bars"], ["Newsletter Editor and Scheduler", "#8b5cf6", "dots"], ["Bookkeeping Helper", "#06b6d4", "visor"],
  ["Client Intake Coordinator", "#ec4899", "bars"], ["Calendar Wrangler", "#6366f1", "dots"]];
const SHORT_LONG = "The second option is cheaper over a year, but the first is easier to cancel. Unless you plan to stay past March, I would pick the first, and keep the other two open until Friday.";
const LONG = "I looked at the three options you sent and here is the short version: the second one is cheaper over a year, but the first one is easier to cancel, so unless you plan to stay past March I would pick the first. I can also draft the message to the venue with both dates if you want, and keep the other two open until Friday.";
(async () => {
  const bots = [];
  for (const n of NAMES) {
    const [name, color, shape] = Array.isArray(n) ? n : [n];
    let b = await H.botByName(name);
    if (!b) { const r = await H.api("POST", "/api/bots", { name, ...(color ? { color, shape } : {}) }); if (!r.ok) throw new Error(`bot ${name}: ${r.status}`); b = await H.botByName(name); }
    bots.push(b);
  }
  const mk = async (name, members) => { const r = await H.api("POST", "/api/groups", { name, lead: members[0].id, members: members.map((b) => b.id) }); if (!r.ok) throw new Error(`group ${name}: ${r.status} ${JSON.stringify(r.body)}`); return r.body.id; };
  const g8 = await mk("Spring workshop launch planning with the whole crew", bots.slice(0, 6));
  const g4 = await mk("Weekly money check", bots.slice(0, 4));
  // The fake Bots follow a script (scripts/fake-claude, "Group chat runs"): each says its lines when the owner writes to the chat.
  const fs = require("fs"), os = require("os"), path = require("path");
  const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);
  const says = {};
  bots.slice(0, 6).forEach((b, i) => { says[b.id] = [i % 2 ? SHORT_LONG : "On it. Back with the shortlist this afternoon."]; });
  for (const [g, n] of [[g8, 6], [g4, 4]]) {
    fs.writeFileSync(SCRIPT, JSON.stringify({ says }));
    await H.api("POST", `/api/groups/${g}/messages`, { text: "@all What do we still need before Friday? Please keep it short, and tell me what only I can do." });
    await H.waitFor(async () => { const d = (await H.api("GET", `/api/groups/${g}`)).body; return d.messages.filter((m) => m.authorId).length >= n - 1; }, { timeout: 90000, what: "the Bots to answer" }).catch((e) => console.log("note:", e.message));
  }
  const hr = await H.api("POST", "/api/huddles", { name: "Which venue should we book for the March workshop", lead: bots[0].id, members: bots.slice(0, 5).map((b) => b.id) });
  console.log("huddle", hr.status);
  if (hr.ok) await H.api("POST", `/api/huddles/${hr.body.id}/ask`, { text: "Which of the two venues should we book for the workshop? Think about price, travel time for guests and cancellation." }).catch(() => {});
  console.log("seeded", bots.length, g8, g4);
})().catch((e) => { console.error(e); process.exit(1); });
