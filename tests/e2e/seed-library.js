#!/usr/bin/env node
// Seeds a dozen mixed files into a running dev server so the Library has something to show.
// Usage: E2E_PORT=3141 node tests/e2e/seed-library.js   (rerunnable: files get uploaded again)
const { chromium } = require("playwright");
const H = require("./helpers");

const BASIC = "Basic " + Buffer.from("x:dev").toString("base64");
const PAGES = [
  ["sunset.png", "png", "linear-gradient(160deg,#ff9a5a,#d6336c 55%,#4c2a85)", "Sunset"],
  ["team-photo.jpg", "jpeg", "radial-gradient(circle at 30% 30%,#8fd3f4,#2b6cb0 60%,#12263f)", "Team"],
  ["chart.png", "png", "repeating-linear-gradient(90deg,#4bc47f 0 40px,#1f6f45 40px 80px)", "Chart"],
];

async function upload(botId, name, body) {
  const r = await fetch(`${H.BASE}/api/bots/${botId}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body });
  if (r.status !== 201) throw new Error(`upload ${name} gave ${r.status}`);
}

(async () => {
  const bots = ((await H.api("GET", "/api/bots")).body || []).filter((b) => !b.hidden);
  if (!bots.length) throw new Error("no Bots");
  const bot = (i) => bots[i % bots.length].id;
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
  const images = [];
  for (const [name, type, bg, label] of PAGES) {
    await page.setContent(`<body style="margin:0;width:800px;height:600px;background:${bg};display:grid;place-items:center;font:700 72px sans-serif;color:#fff">${label}</body>`);
    images.push([name, await page.screenshot({ type })]);
  }
  await browser.close();
  const text = [
    ["meeting-notes.md", "# Weekly sync\n\n- Ship the new Library grid\n- Review the budget draft\n- Book the offsite\n\nAction items:\n1. Maya sends the deck\n2. Sam checks the numbers\n"],
    ["ideas.txt", "Ideas for the launch week\n\nA short video tour\nA changelog post\nA thank-you note to early testers\nAsk three people for quotes\n"],
    ["customers.csv", "name,plan,city\nAda,Pro,Lisbon\nGrace,Team,Boston\nLinus,Free,Helsinki\nMargaret,Pro,Cambridge\n"],
    ["config.json", JSON.stringify({ name: "megabots", version: 3, features: { library: "grid", trash: true }, owners: ["rob"] }, null, 2)],
  ];
  const bin = (head) => Buffer.concat([Buffer.from(head), Buffer.alloc(900, 7)]);
  const other = [["proposal.docx", bin("PK\x03\x04")], ["budget.xlsx", bin("PK\x03\x04")], ["report.pdf", bin("%PDF-1.4\n")], ["pitch.pptx", bin("PK\x03\x04")], ["backup.zip", bin("PK\x03\x04")]];
  let i = 0;
  for (const [n, b] of images) await upload(bot(i++), n, b);
  for (const [n, s] of text) await upload(bot(i++), n, s);
  for (const [n, b] of other) await upload(bot(i++), n, b);
  console.log(`Seeded ${i} files across ${Math.min(i, bots.length)} Bots.`);
})().catch((e) => { console.error(e); process.exit(1); });
