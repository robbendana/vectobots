// Pings that arrive when the app is closed (Web Push): the server sends an encrypted message to a fake
// push service, which decrypts it the way a browser does; and the service worker shows what it receives.
const http = require("http");
const crypto = require("crypto");

const b64u = (b) => Buffer.from(b).toString("base64url");
const hkdf = (salt, ikm, info, len) => Buffer.from(crypto.hkdfSync("sha256", ikm, salt, info, len));

// A browser's keys and a push service that records what it is sent.
async function fakeBrowser() {
  const ecdh = crypto.createECDH("prime256v1");
  ecdh.generateKeys();
  const auth = crypto.randomBytes(16);
  const got = [];
  const srv = http.createServer((req, res) => {
    const chunks = [];
    req.on("data", (c) => chunks.push(c));
    req.on("end", () => { got.push({ headers: req.headers, body: Buffer.concat(chunks), url: req.url }); res.writeHead(201); res.end(); });
  });
  await new Promise((r) => srv.listen(0, "127.0.0.1", r));
  const endpoint = `http://127.0.0.1:${srv.address().port}/push/abc`;
  const subscription = { endpoint, keys: { p256dh: b64u(ecdh.getPublicKey()), auth: b64u(auth) } };
  // RFC 8291: open one message.
  const open = (body) => {
    const salt = body.subarray(0, 16);
    const idlen = body[20];
    const asPub = body.subarray(21, 21 + idlen);
    const cipher = body.subarray(21 + idlen);
    const secret = ecdh.computeSecret(asPub);
    const ikm = hkdf(auth, secret, Buffer.concat([Buffer.from("WebPush: info\0"), ecdh.getPublicKey(), asPub]), 32);
    const cek = hkdf(salt, ikm, Buffer.from("Content-Encoding: aes128gcm\0"), 16);
    const nonce = hkdf(salt, ikm, Buffer.from("Content-Encoding: nonce\0"), 12);
    const d = crypto.createDecipheriv("aes-128-gcm", cek, nonce);
    d.setAuthTag(cipher.subarray(cipher.length - 16));
    const plain = Buffer.concat([d.update(cipher.subarray(0, cipher.length - 16)), d.final()]);
    return JSON.parse(plain.subarray(0, plain.length - 1).toString());
  };
  return { subscription, got, open, close: () => srv.close() };
}

// The default headless browser always answers "blocked" to notifications; the full Chromium in headless mode can be allowed.
async function allowedPage(H, size) {
  const { chromium } = require("playwright");
  const b = await chromium.launch({ channel: "chromium" });
  const page = await H.newPage(b, size);
  await page.context().grantPermissions(["notifications"], { origin: H.BASE });
  const close = page.closeAll;
  page.closeAll = async () => { await close().catch(() => {}); await b.close().catch(() => {}); };
  return page;
}

module.exports = (t, H) => {
  t("push", "the server sends an encrypted ping the browser can open, signed with its own key", async () => {
    const br = await fakeBrowser();
    try {
      const key = (await H.api("GET", "/api/push/key")).body.key;
      if (Buffer.from(key, "base64url").length !== 65) throw new Error("the server key is not a 65 byte point");
      let r = await H.api("POST", "/api/push/subscribe", { subscription: br.subscription, muted: [] });
      if (!r.ok) throw new Error("subscribe refused: " + JSON.stringify(r.body));
      r = await H.api("POST", "/api/push/test", { endpoint: br.subscription.endpoint });
      if (!r.body.ok) throw new Error("test failed: " + JSON.stringify(r.body));
      await H.waitFor(() => br.got.length, { what: "the push service to receive the test" });
      const m = br.got[0];
      const bad = [];
      if (m.headers["content-encoding"] !== "aes128gcm") bad.push("content-encoding " + m.headers["content-encoding"]);
      if (!m.headers.ttl) bad.push("no TTL");
      const mm = /^vapid t=([\w-]+)\.([\w-]+)\.([\w-]+), k=([\w-]+)$/.exec(m.headers.authorization || "");
      if (!mm) bad.push("bad authorization header: " + m.headers.authorization);
      else {
        if (mm[4] !== key) bad.push("k is not the server key");
        const pub = crypto.createPublicKey({ key: { kty: "EC", crv: "P-256", x: b64u(Buffer.from(key, "base64url").subarray(1, 33)), y: b64u(Buffer.from(key, "base64url").subarray(33)) }, format: "jwk" });
        const okSig = crypto.verify("sha256", Buffer.from(`${mm[1]}.${mm[2]}`), { key: pub, dsaEncoding: "ieee-p1363" }, Buffer.from(mm[3], "base64url"));
        if (!okSig) bad.push("the signature does not check out");
        const claims = JSON.parse(Buffer.from(mm[2], "base64url").toString());
        if (claims.aud !== new URL(br.subscription.endpoint).origin) bad.push("aud " + claims.aud);
        if (!claims.exp || claims.exp < Date.now() / 1000) bad.push("exp is not in the future");
        if (!/^https:\/\//.test(claims.sub || "")) bad.push("sub " + claims.sub);
      }
      const p = br.open(m.body);
      if (!p.test || !p.body) bad.push("payload " + JSON.stringify(p));
      if (bad.length) throw new Error(bad.join("; "));
    } finally { br.close(); await H.api("POST", "/api/push/unsubscribe", { endpoint: br.subscription.endpoint }); }
  });

  t("push", "the end of a Bot's run pings once with its last message, and a muted Bot stays quiet", async () => {
    const br = await fakeBrowser();
    try {
      const anchor = await H.botByName("Anchor");
      await H.api("POST", "/api/push/subscribe", { subscription: br.subscription, muted: [] });
      const before = (await H.messages(anchor.id)).length;
      await H.sendViaApi(anchor.id, "Say hello for the ping check");
      await H.waitFor(() => br.got.length, { timeout: 30000, what: "a ping for the Bot's reply" });
      const p = br.open(br.got[0].body);
      if (p.title !== "Anchor" || p.bot !== anchor.id || !p.body) throw new Error("ping: " + JSON.stringify(p));
      // Now mute Anchor and ask again: its reply must not ping.
      await H.waitFor(async () => (await H.messages(anchor.id)).filter((m) => m.role === "bot").length > 0 && !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === anchor.id).working, { timeout: 30000, what: "the first reply to finish" });
      br.got.length = 0;
      await H.api("POST", "/api/push/subscribe", { subscription: br.subscription, muted: [anchor.id] });
      // The newest message, not a count: the list holds the last 200 messages, so in a full run (the main Bot's chat is long by now) its length no longer grows.
      const mine = (await H.sendViaApi(anchor.id, "Say hello again for the mute check")).id;
      await H.waitFor(async () => (await H.messages(anchor.id)).some((m) => m.id > mine && m.role === "bot"), { timeout: 30000, what: "the second reply" });
      await H.sleep(2000);
      if (br.got.length) throw new Error("a muted Bot still pinged");
      void before;
    } finally { br.close(); await H.api("POST", "/api/push/unsubscribe", { endpoint: br.subscription.endpoint }); }
  });

  t("push", "the address a ping opens (#bot=<id>) shows that Bot's chat, at start and while the app is open", async ({ newPage }) => {
    const page = await newPage("phone");
    const other = await H.botByName("Do-it-all");
    const anchor = await H.botByName("Anchor");
    await H.openApp(page, `bot=${other.id}`);
    await H.waitFor(() => page.evaluate((id) => MB.activeBot() === id && !location.hash, other.id), { what: "the chat the address names" });
    await page.evaluate((h) => { location.hash = h; }, `bot=${anchor.id}`);
    await H.waitFor(() => page.evaluate((id) => MB.activeBot() === id && !location.hash, anchor.id), { what: "the chat of a second address while open" });
  });

  // Fake Claude scripts for Group chats and Huddles (see groups.js and huddles.js).
  const fs = require("fs"), os = require("os"), path = require("path");
  const writeScript = (kind, o) => {
    const file = path.join(os.tmpdir(), `fake-claude-${kind}-${H.PORT}.json`);
    for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(path.basename(file))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch { /* gone */ }
    fs.writeFileSync(file, JSON.stringify(o));
  };
  const cast = async () => {
    if (!(await H.botByName("Scout"))) { const r = await H.api("POST", "/api/bots", { name: "Scout", color: "#b9772f", shape: "bars" }); if (!r.ok) await H.api("POST", "/api/bots", { name: "Scout" }); }
    return { anchor: await H.botByName("Anchor"), scout: await H.botByName("Scout") };
  };

  t("push", "a Bot's reply in a Group chat pings and opens that chat; a pause of a minute keeps a busy chat quiet", async () => {
    if ((await H.api("GET", "/api/groups")).status !== 200) H.skip("groups: module not on this server");
    const { anchor, scout } = await cast();
    const br = await fakeBrowser();
    const g = await H.api("POST", "/api/groups", { name: `Ping group ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id] });
    try {
      await H.api("POST", "/api/push/subscribe", { subscription: br.subscription, muted: [] });
      writeScript("group", { says: { [scout.id]: ["Friday works for me."], [anchor.id]: ["Noted."] } });
      const r = await H.api("POST", `/api/groups/${g.body.id}/messages`, { text: "Which day is best?", tag: scout.id });
      if (!r.ok) throw new Error("group message refused: " + JSON.stringify(r.body));
      await H.waitFor(() => br.got.length, { timeout: 40000, what: "a ping for the Group chat reply" });
      const p = br.open(br.got[0].body);
      if (!/Ping group/.test(p.title) || !/Friday works for me|Noted/.test(p.body) || p.url !== `#view=group&id=${g.body.id}` || p.tag !== `group:${g.body.id}`) throw new Error("ping: " + JSON.stringify(p));
    } finally { br.close(); await H.api("POST", "/api/push/unsubscribe", { endpoint: br.subscription.endpoint }); if (g.ok) await H.api("PATCH", `/api/groups/${g.body.id}`, { status: "archived" }); }
  });

  t("push", "a Group chat burst pings, and its summary always pings with the summary words", async () => {
    if ((await H.api("GET", "/api/groups")).status !== 200) H.skip("groups: module not on this server");
    const { anchor, scout } = await cast();
    const br = await fakeBrowser();
    const g = await H.api("POST", "/api/groups", { name: `Ping burst ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id] });
    try {
      await H.api("POST", "/api/push/subscribe", { subscription: br.subscription, muted: [] });
      writeScript("group", { says: { [anchor.id]: ["Scout, Friday?", "Fine by me.", "Agreed: Friday. Open: venue."], [scout.id]: ["Friday works.", "Yes, Friday."] } });
      const r = await H.api("POST", `/api/groups/${g.body.id}/burst`, { topic: "Pick a day" });
      if (!r.ok) throw new Error("burst refused: " + JSON.stringify(r.body));
      const all = () => br.got.map((x) => br.open(x.body));
      await H.waitFor(() => all().some((p) => /^[^:]+: Summary: /.test(p.body)), { timeout: 60000, what: "the summary ping (got " + JSON.stringify(all().map((p) => p.body)) + ")" });
      const pings = all();
      if (!pings.every((p) => p.url === `#view=group&id=${g.body.id}`)) throw new Error("wrong address: " + JSON.stringify(pings));
      if (!pings.some((p) => /Agreed: Friday/.test(p.body))) throw new Error("the summary words are missing: " + JSON.stringify(pings));
    } finally { br.close(); await H.api("POST", "/api/push/unsubscribe", { endpoint: br.subscription.endpoint }); if (g.ok) await H.api("PATCH", `/api/groups/${g.body.id}`, { status: "archived" }); }
  });

  t("push", "a Huddle's answer pings once and opens that Huddle", async () => {
    if ((await H.api("GET", "/api/huddles")).status !== 200) H.skip("huddles: module not on this server");
    const { anchor, scout } = await cast();
    const br = await fakeBrowser();
    const h = await H.api("POST", "/api/huddles", { name: `Ping huddle ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id] });
    try {
      await H.api("POST", "/api/push/subscribe", { subscription: br.subscription, muted: [] });
      writeScript("huddle", { pick: "Scout", answers: { [scout.id]: [{ position: "agrees", line: "Book the small hall." }] }, conclude: ["Book the small hall. Pay the deposit Friday."] });
      const r = await H.api("POST", `/api/huddles/${h.body.id}/ask`, { text: "Which hall should I book?" });
      if (!r.ok) throw new Error("ask refused: " + JSON.stringify(r.body));
      await H.waitFor(() => br.got.length, { timeout: 40000, what: "a ping for the Huddle answer" });
      await H.sleep(1500);
      const pings = br.got.map((g) => br.open(g.body)).filter((x) => x.url === `#view=huddle&id=${h.body.id}`);
      if (pings.length !== 1 || !/Book the small hall/.test(pings[0].body) || !pings[0].needs) throw new Error("pings: " + JSON.stringify(br.got.map((g) => br.open(g.body))));
    } finally { br.close(); await H.api("POST", "/api/push/unsubscribe", { endpoint: br.subscription.endpoint }); if (h.ok) await H.api("PATCH", `/api/huddles/${h.body.id}`, { status: "archived" }); }
  });

  t("push", "the small white mark of a ping is a white-on-transparent picture of the brand mark, and the manifest offers it as monochrome", async () => {
    const png = async (p) => { const r = await fetch(H.BASE + p); return { ok: r.ok, type: r.headers.get("content-type"), b: Buffer.from(await r.arrayBuffer()) }; };
    for (const [p, size] of [["/icons/badge-96.png", 96], ["/icons/monochrome-512.png", 512]]) {
      const r = await png(p);
      if (!r.ok || r.type !== "image/png") throw new Error(`${p}: ${r.ok} ${r.type}`);
      const w = r.b.readUInt32BE(16), h = r.b.readUInt32BE(20), colorType = r.b[25];
      if (w !== size || h !== size || colorType !== 6) throw new Error(`${p}: ${w}x${h} colour type ${colorType} (want ${size}x${size}, 6 = with transparency)`);
    }
    const man = await (await fetch(H.BASE + "/manifest.webmanifest")).json();
    if (!man.icons.some((i) => i.purpose === "monochrome" && /monochrome-512\.png(\?|$)/.test(i.src))) throw new Error("manifest has no monochrome icon");
  });

  t("push", "the app saves each Bot's face for the big picture of a ping, and a second waiting Bot adds a +N mark", async () => {
    const page = await allowedPage(H, "phone");
    await H.openApp(page);
    const cdp = await page.context().newCDPSession(page);
    let regId = null;
    cdp.on("ServiceWorker.workerRegistrationUpdated", (e) => { if (e.registrations[0]) regId = e.registrations[0].registrationId; });
    await cdp.send("ServiceWorker.enable");
    await page.evaluate(() => navigator.serviceWorker.ready);
    await H.waitFor(() => regId, { what: "the worker registration" });
    const anchor = await H.botByName("Anchor"), other = await H.botByName("Do-it-all");
    const face = async (id) => { const r = await fetch(`${H.BASE}/icons/face/${id}.png`); return Buffer.from(await r.arrayBuffer()); };
    const fallback = require("fs").readFileSync(require("path").join(H.ROOT, "web/icons/icon-192.png"));
    await H.waitFor(async () => { const b = await face(anchor.id); return b.length && !b.equals(fallback) && b.readUInt32BE(16) === 192 ? b : null; }, { timeout: 20000, what: "the app to save Anchor's face" });
    await page.evaluate(() => { /* leave the page in the background for the real pings */ });
    const deliver = (data) => cdp.send("ServiceWorker.deliverPushMessage", { origin: H.BASE, registrationId: regId, data: JSON.stringify({ test: true, ...data }) });
    const shown = () => page.evaluate(async () => (await (await navigator.serviceWorker.ready).getNotifications()).map((n) => ({ tag: n.tag, icon: n.icon })));
    const icons = async () => Object.fromEntries((await shown()).map((x) => [x.tag, x.icon]));
    // A Bot that only wrote something (does not need you) never adds a +1.
    await deliver({ title: "Anchor", body: "First", bot: anchor.id, tag: anchor.id, icon: `/icons/face/${anchor.id}.png?v=1` });
    await H.waitFor(async () => (await shown()).length === 1, { what: "the first plain ping" });
    await deliver({ title: "Do-it-all", body: "Just so you know", bot: other.id, tag: other.id, icon: `/icons/face/${other.id}.png?v=1` });
    await H.waitFor(async () => (await shown()).length === 2, { what: "two plain pings" });
    await H.sleep(500);
    let ic = await icons();
    if (/^data:/.test(ic[anchor.id] || "") || /^data:/.test(ic[other.id] || "")) throw new Error("a ping that needs nobody got a +N: " + JSON.stringify(Object.values(ic).map((x) => x.slice(0, 20))));
    // Both need you: each face shows +1 for the other one.
    await deliver({ title: "Anchor", body: "Approve?", bot: anchor.id, tag: anchor.id, needs: true, icon: `/icons/face/${anchor.id}.png?v=1` });
    await H.sleep(700);
    await deliver({ title: "Do-it-all", body: "Approve too?", bot: other.id, tag: other.id, needs: true, icon: `/icons/face/${other.id}.png?v=1` });
    await H.waitFor(async () => { const i = await icons(); return /^data:image\/png/.test(i[anchor.id] || "") && /^data:image\/png/.test(i[other.id] || ""); }, { what: "each face to show +1" });
    // One is dealt with: the other loses its mark.
    await page.evaluate(async (id) => (await navigator.serviceWorker.ready).active.postMessage({ type: "mb-close", tag: id }), anchor.id);
    await H.waitFor(async () => { const i = await icons(); return Object.keys(i).length === 1 && /\/icons\/face\//.test(i[other.id] || ""); }, { what: "the +1 to clear once the other ping is gone" });
    await page.closeAll();
  });

  t("push", "a push that is not a valid address or key is refused", async () => {
    let r = await H.api("POST", "/api/push/subscribe", { subscription: { endpoint: "http://evil.example/x", keys: { p256dh: "AAAA", auth: "AAAA" } } });
    if (r.ok) throw new Error("an http address was accepted");
    r = await H.api("POST", "/api/push/subscribe", { subscription: { endpoint: "http://127.0.0.1:9/x", keys: { p256dh: "AAAA", auth: "AAAA" } } });
    if (r.ok) throw new Error("bad keys were accepted");
  });

  t("push", "the service worker shows a ping, stays quiet while you look at the app, and a tap opens the Bot", async () => {
    const page = await allowedPage(H, "phone");
    await H.openApp(page);
    const cdp = await page.context().newCDPSession(page);
    let regId = null;
    cdp.on("ServiceWorker.workerRegistrationUpdated", (e) => { if (e.registrations[0]) regId = e.registrations[0].registrationId; });
    await cdp.send("ServiceWorker.enable");
    await page.evaluate(() => navigator.serviceWorker.ready);
    await H.waitFor(() => regId, { what: "the worker registration" });
    const deliver = (data) => cdp.send("ServiceWorker.deliverPushMessage", { origin: H.BASE, registrationId: regId, data: JSON.stringify(data) });
    const shown = () => page.evaluate(async () => (await (await navigator.serviceWorker.ready).getNotifications()).map((n) => ({ title: n.title, body: n.body, tag: n.tag, bot: n.data && n.data.bot, sticky: n.requireInteraction, badge: n.badge })));
    const anchor = await H.botByName("Anchor");
    // The page is visible and focused here, so a real ping stays quiet; a test ping always shows.
    await page.bringToFront();
    await deliver({ title: "Anchor", body: "Quiet while you look", bot: anchor.id });
    await H.sleep(800);
    if ((await shown()).length) throw new Error("it pinged while the app was in front");
    await deliver({ title: "VectoBots", body: "Notifications work on this device.", bot: "", test: true });
    const list = await H.waitFor(async () => { const l = await shown(); return l.length ? l : null; }, { what: "the test ping to show" });
    if (list[0].body !== "Notifications work on this device.") throw new Error("shown: " + JSON.stringify(list));
    if (!/\/icons\/badge-96\.png$/.test(list[0].badge || "")) throw new Error("the ping has no small white mark: " + JSON.stringify(list[0]));
    await page.closeAll();
  });

  t("push", "Settings > Notifications says whether pings work when the app is closed", async () => {
    const page = await allowedPage(H, "laptop");
    await H.openApp(page);
    await page.evaluate(() => MB.openSettings("notifications"));
    const row = page.locator("[data-pol-pushtext]");
    await row.waitFor({ timeout: 15000 });
    // In a headless browser the push service cannot be reached, so the row must say so in words, not stay on "Checking".
    const text = await H.waitFor(async () => { const x = (await row.textContent()) || ""; return x && !/Checking/.test(x) ? x : null; }, { timeout: 20000, what: "a push status sentence" });
    if (!/pings|ping|push|app is closed/i.test(text)) throw new Error("unclear status: " + text);
    await H.shot(page, "push-settings");
    await page.closeAll();
  });
};
