// Real screenshots of the "Email and calendar" card (web/features/mail.js) on the Apps page, and a check that Connect really goes
// through the Microsoft sign-in flow against a FAKE Microsoft (a tiny local server; nothing reaches real Google or Microsoft).
// Starts its own botd twice (Pro, then Free) on throwaway data. Run: node tests/mail-shots.js   (needs target/debug/botd built)
// Env: SHOTS_OUT (default /mnt/project-files/connectors-build/mail), MAIL_PORT (default 3170).
const { spawn } = require("child_process");
const fs = require("fs");
const http = require("http");
const os = require("os");
const path = require("path");
const { chromium } = require("playwright");

const ROOT = path.resolve(__dirname, "..");
const OUT = process.env.SHOTS_OUT || "/mnt/project-files/connectors-build/mail";
const PORT = Number(process.env.MAIL_PORT || 3170);
const FAKE = PORT + 50;
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
fs.mkdirSync(OUT, { recursive: true });

const seen = [];
function fakeMicrosoft() {
  const jwt = "x." + Buffer.from(JSON.stringify({ preferred_username: "rob@outlook.test" })).toString("base64url") + ".y";
  return new Promise((res) => {
    const s = http.createServer((req, rsp) => {
      const u = new URL(req.url, `http://127.0.0.1:${FAKE}`);
      if (u.pathname.endsWith("/authorize")) {
        seen.push(Object.fromEntries(u.searchParams));
        rsp.writeHead(302, { location: `${u.searchParams.get("redirect_uri")}?code=fake-code&state=${u.searchParams.get("state")}` });
        return rsp.end();
      }
      if (u.pathname.endsWith("/token")) {
        let b = ""; req.on("data", (c) => (b += c)); req.on("end", () => {
          seen.push({ token: Object.fromEntries(new URLSearchParams(b)) });
          rsp.writeHead(200, { "content-type": "application/json" });
          rsp.end(JSON.stringify({ access_token: "tok-fake", refresh_token: "ref-fake", expires_in: 3600, id_token: jwt, scope: "Mail.Read" }));
        });
        return;
      }
      rsp.writeHead(404); rsp.end();
    });
    s.listen(FAKE, "127.0.0.1", () => res(s));
  });
}

async function startBotd(plan) {
  const data = fs.mkdtempSync(path.join(os.tmpdir(), "mail-shots-"));
  for (const d of ["bin", "data", "workspace"]) fs.mkdirSync(path.join(data, d));
  fs.symlinkSync(path.join(ROOT, "scripts", "fake-claude"), path.join(data, "bin", "claude"));
  fs.writeFileSync(path.join(data, "vault.key"), Buffer.from("v".repeat(48)).toString("base64"));
  fs.writeFileSync(path.join(data, "plugins.key"), "a-test-only-plugins-key-of-enough-length");
  const env = {
    ...process.env, PATH: `${path.join(data, "bin")}:${process.env.PATH}`, PORT: String(PORT), HOST: "127.0.0.1", AUTH_PASSWORD: "dev", VAULT_KEY_FILE: path.join(data, "vault.key"),
    PLUGINS_KEY_FILE: path.join(data, "plugins.key"), DATA_DIR: path.join(data, "data"), WORKSPACE_DIR: path.join(data, "workspace"), WEB_DIR: path.join(ROOT, "web"),
    STARTER_BOTS: path.join(ROOT, "deploy", "starter-bots.json"), USER_NAME: "Rob", BOTD_FEED_PICS: "0", BOTD_ASSUME_SIGNED_IN: "1", BOTD_DEV_BOT_TOKEN: "dev-bot-token-0123456789",
    RUN_TIMEOUT_MINUTES: "5", TZ: "America/Mexico_City", VECTOBOTS_PLAN: plan, PUBLIC_URL: `http://127.0.0.1:${PORT}`, VECTOBOTS_TEST_BASE_MSLOGIN: `http://127.0.0.1:${FAKE}`,
  };
  const p = spawn(path.join(ROOT, "target", "debug", "botd"), [], { cwd: data, env, stdio: "ignore" });
  for (let i = 0; i < 60; i++) {
    try { const r = await fetch(`http://127.0.0.1:${PORT}/healthz`); if (r.ok) break; } catch {}
    await sleep(500);
  }
  await fetch(`http://127.0.0.1:${PORT}/api/settings`, { method: "PUT", headers: { Authorization: AUTH, "content-type": "application/json" }, body: JSON.stringify({ first_run_done: "1" }) });
  return { stop: () => { p.kill("SIGKILL"); fs.rmSync(data, { recursive: true, force: true }); } };
}

const api = async (method, p, body) => {
  const r = await fetch(`http://127.0.0.1:${PORT}${p}`, { method, headers: { Authorization: AUTH, ...(body ? { "content-type": "application/json" } : {}) }, body: body ? JSON.stringify(body) : undefined });
  const t = await r.text(); try { return { ok: r.ok, status: r.status, body: JSON.parse(t) }; } catch { return { ok: r.ok, status: r.status, body: t }; }
};

const SIZES = [["412", { width: 412, height: 915 }], ["1280", { width: 1280, height: 633 }]];

async function open(browser, size, text) {
  const ctx = await browser.newContext({ viewport: size, httpCredentials: { username: "x", password: "dev" }, colorScheme: "light", deviceScaleFactor: 1 });
  await ctx.addInitScript((tx) => { try { localStorage.setItem("mb-theme", "light"); localStorage.setItem("mb-text-size", tx); localStorage.setItem("mb-onboarded", "1"); } catch {} }, text);
  const page = await ctx.newPage();
  await ctx.request.post(`http://127.0.0.1:${PORT}/login`, { form: { password: "dev", next: "/" }, maxRedirects: 0 }).catch(() => {});
  page.on("pageerror", (e) => console.log("page error:", e.message));
  await page.goto(`http://127.0.0.1:${PORT}/`);
  try { await page.waitForFunction(() => typeof MB !== "undefined" && MB.openApps && MB.mailCard, null, { timeout: 15000 }); } catch (e) { console.log("page is:", page.url(), (await page.content()).slice(0, 600)); throw e; }
  return { ctx, page };
}

async function openApps(page) {
  await page.waitForFunction(() => MB.bots().length > 0, null, { timeout: 15000 });
  await page.evaluate(() => MB.openApps());
  try { await page.locator(".ml-card").waitFor({ state: "visible", timeout: 10000 }); } catch (e) { await page.screenshot({ path: path.join(OUT, "dbg.png") }); console.log(await page.evaluate(() => document.querySelector("#apps")?.innerText.slice(0, 400))); throw e; }
}

async function shot(browser, name, prepare) {
  for (const [w, size] of SIZES) {
    for (const [tl, text] of [["normal", "mockup"], ["larger", "larger"]]) {
      const { ctx, page } = await open(browser, size, text);
      await openApps(page);
      if (prepare) await prepare(page);
      await page.evaluate(() => document.querySelectorAll("#apps *").forEach((el) => { if (el.scrollTop) el.scrollTop = 0; }));
      await sleep(400);
      await page.screenshot({ path: path.join(OUT, `${name}-${w}-light-${tl}.png`) });
      await ctx.close();
    }
  }
  console.log("shot", name);
}

(async () => {
  const fake = await fakeMicrosoft();
  const browser = await chromium.launch();
  let failed = 0;
  const check = (what, ok) => { console.log(`${ok ? "ok  " : "FAIL"} ${what}`); if (!ok) failed++; };
  try {
    // ---- Pro: not set up, app key saved, connected through the sign-in flow
    let srv = await startBotd("pro");
    await shot(browser, "card-not-set-up", async (page) => {
      await page.locator(".ml-card [data-p=google][data-ml=pick]").click();
    });
    await api("POST", "/api/plugin-apps/microsoft", { clientId: "11111111-2222-3333-4444-555555555555", clientSecret: "" });
    await shot(browser, "card-app-key-saved", async (page) => { await page.locator(".ml-card [data-p=microsoft][data-ml=pick]").click(); });
    // The real click on Connect: botd -> fake Microsoft authorize -> back to /oauth/callback -> Apps.
    {
      const { ctx, page } = await open(browser, SIZES[1][1], "mockup");
      await openApps(page);
      await page.locator(".ml-card [data-p=microsoft][data-ml=pick]").click();
      await page.locator(".ml-card [data-ml=connect]").click();
      await page.waitForURL(/oauth\/callback|#accounts|\/$/, { timeout: 15000 }).catch(() => {});
      await sleep(2500);
      await ctx.close();
      const v = (await api("GET", "/api/plugins")).body;
      const o = v.plugins.find((p) => p.id === "outlook");
      check("Connect reached the sign-in and Outlook is connected", !!o && o.connected === true);
      console.log("   outlook access:", JSON.stringify(o?.access));
      check("the account shown is the Microsoft sign-in name", o?.account === "rob@outlook.test");
      const a = seen.find((s) => s.client_id);
      check("authorize had PKCE S256 and the app's client id", a?.code_challenge_method === "S256" && a?.code_challenge?.length >= 43 && a?.client_id === "11111111-2222-3333-4444-555555555555");
      check("authorize asked for the mail and calendar scopes", ["Mail.Read", "Mail.Send", "Calendars.ReadWrite", "offline_access"].every((s) => a?.scope?.split(" ").includes(s)));
      const t = seen.find((s) => s.token)?.token;
      check("token exchange sent the PKCE verifier and no secret (public client)", t?.code_verifier?.length >= 43 && !t.client_secret);
      check("the app answer holds no key", !JSON.stringify(v).includes("tok-fake") && !JSON.stringify(v).includes("ref-fake"));
    }
    await shot(browser, "card-connected", async (page) => { await page.locator(".ml-card [data-ml=connect], .ml-card .ml-acct").first().waitFor(); });
    srv.stop();

    // ---- Free: Outlook connected, then Google shows the limit
    srv = await startBotd("free");
    await api("POST", "/api/plugin-apps/microsoft", { clientId: "11111111-2222-3333-4444-555555555555", clientSecret: "" });
    await api("POST", "/api/plugins", { catalog: "outlook" });
    const c = await api("POST", "/api/plugins/outlook/connect", { origin: `http://127.0.0.1:${PORT}` });
    const loc = (await fetch(c.body.url, { redirect: "manual" })).headers.get("location");
    await fetch(loc, { headers: { Authorization: AUTH } });
    await sleep(800);
    const lim = await api("POST", "/api/plugins", { catalog: "gmail" });
    check("Free: a second email app is refused with plain words", !lim.ok && /Free includes one email app/.test(JSON.stringify(lim.body)));
    console.log("   server said:", JSON.stringify(lim.body));
    await shot(browser, "card-free-limit", async (page) => { await page.locator(".ml-card [data-p=google][data-ml=pick]").click(); });
    const bot = await api("GET", "/api/bots");
    const evil = await fetch(`http://127.0.0.1:${PORT}/api/plugin-apps/microsoft`, { method: "POST", headers: { Authorization: "Bearer dev-bot-token-0123456789", "content-type": "application/json" }, body: JSON.stringify({ clientId: "x", clientSecret: "y" }) });
    check("a Bot token is refused on the app key route", evil.status === 403);
    srv.stop();
  } finally {
    await browser.close();
    fake.close();
  }
  console.log(failed ? `${failed} checks failed` : "all checks passed");
  process.exit(failed ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
