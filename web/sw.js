// The service worker. It lets the phone install the app and shows a calm page when the
// server can't be reached. It never caches app data: everything still comes live from the server.
const OFFLINE = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="theme-color" content="#08090a"><title>{{product}}</title>
<style>html,body{height:100%;margin:0;background:#08090a;color:#f1f2f4;font:400 15px/1.45 system-ui,sans-serif}main{height:100%;display:grid;place-items:center;text-align:center;padding:24px;box-sizing:border-box}p{color:#a8acb5;margin:6px 0 0}.s{width:18px;height:18px;margin:0 auto 14px;border-radius:50%;border:2px solid #25282d;border-top-color:#a8acb5;animation:r .9s linear infinite}@keyframes r{to{transform:rotate(360deg)}}</style></head>
<body><main><div><div class="s"></div><b>Can't reach your server</b><p>Check that Tailscale is on. Trying again…</p></div></main>
<script>const go=()=>location.reload();addEventListener("online",go);setInterval(()=>fetch("/healthz",{cache:"no-store"}).then(r=>r.ok&&go()).catch(()=>{}),4000)</script></body></html>`;

self.addEventListener("install", () => self.skipWaiting());
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (e) => {
  if (e.request.mode !== "navigate") return; // assets and API calls go straight to the network
  e.respondWith(fetch(e.request).catch(() => new Response(OFFLINE, { headers: { "content-type": "text/html; charset=utf-8" } })));
});

// The face with a "+N" mark in its corner, as a picture the notification can show.
async function withCount(url, n) {
  const blob = await (await fetch(url)).blob();
  const img = await createImageBitmap(blob);
  const S = 192, c = new OffscreenCanvas(S, S), g = c.getContext("2d");
  g.drawImage(img, 0, 0, S, S);
  g.fillStyle = "#141518"; g.beginPath(); g.arc(S - 38, S - 38, 36, 0, Math.PI * 2); g.fill();
  g.fillStyle = "#ffffff"; g.font = "700 40px system-ui, sans-serif"; g.textAlign = "center"; g.textBaseline = "middle";
  g.fillText("+" + n, S - 38, S - 36);
  const buf = new Uint8Array(await (await c.convertToBlob({ type: "image/png" })).arrayBuffer());
  let bin = ""; for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000));
  return "data:image/png;base64," + btoa(bin);
}

// A Bot's ping shows its face with "+N", N being how many OTHER Bots have a ping that needs the owner
// (a question, an approval, a failure). Called after a ping arrives and after one is closed, so the marks
// update or disappear. A ping is only drawn again when its number changed (and then silently).
const othersNeeding = (list, tag) => new Set(list.filter((x) => x.tag !== tag && x.data && x.data.face && x.data.needs).map((x) => x.tag)).size;

async function refreshCounts() {
  try {
    const list = await self.registration.getNotifications();
    for (const n of list) {
      const d = n.data || {};
      if (!d.face || !d.plain) continue;
      const want = othersNeeding(list, n.tag);
      if ((d.count || 0) === want) continue;
      let icon = d.plain;
      if (want) { try { icon = await withCount(d.plain, want); } catch { /* keep the plain face */ } }
      await self.registration.showNotification(n.title, { body: n.body, tag: n.tag, icon, badge: "/icons/badge-96.png", requireInteraction: n.requireInteraction, silent: true, timestamp: n.timestamp, data: { ...d, count: want } });
    }
  } catch { /* leave the pings as they are */ }
}
self.addEventListener("notificationclose", (e) => e.waitUntil(refreshCounts()));

// Pings from the server (Web Push). The message arrives encrypted from the server; the browser opens it
// and wakes this file even when the app is closed. If you are already looking at the app, stay quiet.
self.addEventListener("push", (e) => {
  let d = {};
  try { d = e.data ? e.data.json() : {}; } catch { d = { body: e.data ? e.data.text() : "" }; }
  e.waitUntil((async () => {
    const wins = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    if (!d.test && wins.some((w) => w.visibilityState === "visible" && w.focused)) return;
    const tag = d.tag || d.bot || "mb";
    // The arriving ping gets its picture first (its face, with +N when other Bots need you), within 1.5 s, and is shown ONCE
    // with its sound. Only the other pings are redrawn afterwards, silently.
    let icon = d.icon || "/icons/icon-192.png", count = 0;
    if (d.icon) {
      try {
        count = othersNeeding(await self.registration.getNotifications(), tag);
        if (count) icon = await Promise.race([withCount(d.icon, count), new Promise((_, no) => setTimeout(() => no(new Error("slow")), 1500))]);
      } catch { icon = d.icon; count = 0; }
    }
    await self.registration.showNotification(d.title || "{{product}}", {
      body: d.body || "Sent you a new message.",
      tag,
      renotify: !!d.needs, // only a question that needs you makes a new sound for the same Bot
      icon,
      badge: "/icons/badge-96.png", // the small white VectoBots mark on the left of the ping
      requireInteraction: !!d.needs, // a question or approval stays until you deal with it
      data: { url: d.url || (d.bot ? "#bot=" + d.bot : ""), face: !!d.icon, plain: d.icon || "", needs: !!d.needs, count },
    });
    await refreshCounts();
  })());
});

// Tapping a ping opens that Bot's chat.
self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  // A ping shown before this update carries the Bot, not an address: it still opens that Bot's chat.
  const nd = e.notification.data || {};
  const hash = nd.url || (nd.bot ? "#bot=" + encodeURIComponent(nd.bot) : "");
  e.waitUntil((async () => {
    const wins = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    const w = wins.find((c) => "focus" in c);
    if (w) {
      await w.focus();
      if (hash) w.postMessage({ type: "mb-open-hash", hash });
      return;
    }
    await self.clients.openWindow("/" + hash);
  })());
});

// The app tells us a chat was opened or a card answered: take that Bot's pings off the screen.
self.addEventListener("message", (e) => {
  if (!e.data || e.data.type !== "mb-close" || !e.data.tag) return;
  e.waitUntil(self.registration.getNotifications({ tag: e.data.tag }).then((l) => { l.forEach((n) => n.close()); return refreshCounts(); }));
});
