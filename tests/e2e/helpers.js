// Shared helpers for the end-to-end checks. Plain Node, uses only `playwright` and built-ins.
const { spawnSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const PORT = process.env.E2E_PORT || process.env.PORT || "3112";
const BASE = `http://127.0.0.1:${PORT}`;
const ROOT = path.resolve(__dirname, "..", "..");
const BOTCTL = path.join(ROOT, "target", "debug", "botctl");
const BOT_TOKEN = "dev-bot-token-0123456789";
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const FAST = !!process.env.E2E_FAST;
// "laptop" is the owner's real laptop window; the checks added after the design review use it and "phone".
const SIZES = { desktop: { width: 1280, height: 800 }, laptop: { width: 1280, height: 633 }, phone: { width: 390, height: 844 }, phone412: { width: 412, height: 915 } };

// Screenshots go to the shared mount; set E2E_SHOTS to write somewhere else.
let shotDir = process.env.E2E_SHOTS || "/mnt/project-files/screens-phase-a/e2e";
try { fs.mkdirSync(shotDir, { recursive: true }); } catch {
  shotDir = path.join(require("os").tmpdir(), "megabots-e2e-shots");
  fs.mkdirSync(shotDir, { recursive: true });
}

class Skip extends Error {}
const skip = (why) => { throw new Skip(why); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// api(method, path, body, opts): JSON request as the signed-in user. Returns { status, ok, body }.
async function api(method, p, body, opts = {}) {
  const headers = { ...(opts.headers || {}) };
  if (!opts.noAuth) headers.Authorization = AUTH;
  if (body !== undefined) headers["Content-Type"] = "application/json";
  const res = await fetch(BASE + p, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
  const text = await res.text();
  let parsed = text;
  try { parsed = JSON.parse(text); } catch {}
  return { status: res.status, ok: res.ok, body: parsed };
}

// botctl(botId, ...args): run the Bot CLI as that Bot. Returns { code, out }.
function botctl(botId, ...args) {
  const r = spawnSync(BOTCTL, args, {
    encoding: "utf8", timeout: 60000,
    env: { ...process.env, BOT_API: BASE, BOT_TOKEN, BOT_ID: botId },
  });
  return { code: r.status, out: ((r.stdout || "") + (r.stderr || "")).trim() };
}

// waitFor(fn, {timeout, interval, what}): polls until fn returns something truthy.
async function waitFor(fn, { timeout = 15000, interval = 250, what = "condition" } = {}) {
  const end = Date.now() + timeout;
  let last;
  while (Date.now() < end) {
    try { const v = await fn(); if (v) return v; } catch (e) { last = e; }
    await sleep(interval);
  }
  throw new Error(`Timed out after ${timeout} ms waiting for ${what}${last ? ` (${last.message})` : ""}`);
}

async function botByName(name) {
  const r = await api("GET", "/api/bots");
  return (r.body || []).find((b) => b.name === name);
}

// newPage(browser, "desktop" | "phone", extra): a page that records console and page errors in page.errors. `extra` adds browser
// settings (for example { timezoneId: "Asia/Tokyo" } to run the browser in another time zone).
async function newPage(browser, size = "desktop", extra = {}) {
  const ctx = await browser.newContext({
    viewport: SIZES[size], deviceScaleFactor: Number(process.env.E2E_SCALE) || 1, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") },
    hasTouch: size === "phone", isMobile: size === "phone", ...extra,
  });
  // The sign-in header is for this server only. Sent to another host (a font a Library page loads from Google Fonts) it makes the
  // browser ask that host for leave first, the host says no, and the page reports an error no real browser would see.
  const own = new URL(BASE).origin;
  await ctx.route((u) => /^https?:$/.test(u.protocol) && u.origin !== own, (route) => {
    const headers = { ...route.request().headers() };
    delete headers.authorization;
    route.continue({ headers }).catch(() => {});
  });
  const page = await ctx.newPage();
  page.errors = [];
  page.size = size;
  page.on("console", (m) => {
    if (m.type() !== "error") return;
    if (/favicon/.test(m.location().url || "")) return;
    page.errors.push(`console: ${m.text()}`);
  });
  page.on("pageerror", (e) => page.errors.push(`pageerror: ${e.message} @ ${(e.stack||"").split("\n")[1]||""}`));
  page.closeAll = () => ctx.close();
  // A page in the checks is a returning owner (back within two hours): the app reopens the last chat, which the checks expect.
  // { firstVisit: true } leaves the visit time unset, so the app opens on Today as it does the first time on a device. (That key in `extra` is ours; the browser ignores it.)
  if (!extra.firstVisit) await ctx.addInitScript(() => { try { if (!localStorage.getItem("mb.lastSeen")) localStorage.setItem("mb.lastSeen", String(Date.now())); } catch { /* no storage */ } });
  return page;
}

// Where a project's parts are on screen. In this base the page shows them all at once, so these do nothing; a later stage that moves them
// (side tabs, a Jobs sheet on the phone, a door before New Bot) fills the bodies in, so the checks never change.
// "decisions" | "notes" | "jobs" on a project's page.
async function projectPart(page, part) {
  // The sprint page shows the goal, what needs you and who is doing what; Jobs, Decisions, Notes and the conversation are one line each under "More".
  await page.locator(".rm-home, .rm-subbar").first().waitFor({ state: "visible", timeout: 15000 });
  const bar = page.locator(".rm-subbar");
  if (await bar.count()) {
    if ((await page.locator(`.rm-subbar [data-rm="home"]`).count()) && !(await page.locator(`.rm-subbar b`).filter({ hasText: SUB_WORDS[part] }).count())) await page.locator('.rm-subbar [data-rm="home"]').click();
    else return;
  }
  const row = page.locator(`[data-rm="sub"][data-sub="${part}"]`);
  await row.waitFor({ state: "visible", timeout: 8000 });
  await row.click();
  await page.locator(".rm-subbar").waitFor({ state: "visible", timeout: 8000 });
}
const SUB_WORDS = { jobs: "All jobs", notes: "Notes between Bots", decisions: "Decided without you", chat: "Conversation" };
// After the click on New Bot: the short sheet is open. This also opens "More options" (the AI, how it moves, the job fields), which
// the checks that choose an AI or fill in the job need.
async function newBotByHand(page, { more = true } = {}) {
  await page.locator("#nb-name").waitFor({ state: "visible", timeout: 10000 });
  if (more && !(await page.locator("#nb-more").evaluate((d) => d.open))) await page.locator("#nb-more > summary").click();
}

// Bot settings (About this Bot) is a short list; a row with more to it opens in place. Opens the row `id` (runs, routines, notify, more) if it is closed.
async function openFold(page, id) {
  const row = page.locator(`#details [data-dfold="${id}"]`);
  await row.waitFor({ state: "visible", timeout: 10000 });
  if ((await row.getAttribute("aria-expanded")) !== "true") await row.click();
}
// The "..." menu of Bot settings: clicks the item whose words match.
async function botMenuItem(page, re) {
  await page.locator("#d-menu").click();
  await page.locator(".k-pop .k-mi", { hasText: re }).click();
}

// Opens the app and waits until the Bot list has drawn.
async function openApp(page, hash = "") {
  await page.goto(BASE + "/" + (hash ? "#" + hash : ""), { waitUntil: "load" });
  await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
  // The Bots are known before the page has finished starting: it applies the address's page (#view=..., #job/...) a moment later, and a click made
  // in between is undone by it. Wait for that page to show, as a person would not click before it has.
  const want = /^view=([\w-]+)/.exec(hash)?.[1] || (hash.startsWith("job/") ? "job" : null);
  if (want) await page.waitForFunction((v) => MB.state.view === v, want, { timeout: 15000 }).catch(() => {});
}

// Opens the long list of finished work. It is Settings > Activity now (search, filters and day groups live in it); Costs' "Check activity" link goes there.
async function costsAll(page) {
  if (await page.locator('.act.wd .act-find').isVisible().catch(() => false)) return; // already inside
  await page.evaluate(() => MB.openSettings("activity"));
  await page.locator('.act.wd .act-find').waitFor({ state: "visible", timeout: 20000 });
  await sleep(600); // opening a Settings page draws it twice (the call, then the hash change); wait out the second draw before typing in it
}

// Opens a Bot's chat by name (works at both widths).
async function openChat(page, name) {
  const b = await botByName(name);
  if (!b) throw new Error(`No Bot called ${name}`);
  await page.evaluate((id) => MB.openBot(id), b.id);
  await page.waitForSelector("#input", { state: "visible", timeout: 10000 });
  return b;
}

async function sendViaApi(botId, text) {
  const r = await api("POST", `/api/bots/${botId}/messages`, { text });
  if (!r.ok) throw new Error(`Send failed: ${r.status}`);
  return r.body;
}

async function messages(botId) {
  return (await api("GET", `/api/bots/${botId}/messages`)).body || [];
}

async function shot(page, name) {
  // The first load and every change of place play a one-time arrival motion (the .boot and .swap pops, about 1.8 s and 0.9 s): a picture taken in the middle
  // shows a dim sidebar, no logo and missing rows. Wait for those to end (never for the endless loops), at most 3 s.
  try { await page.evaluate(() => Promise.race([Promise.all(document.getAnimations().filter((a) => a.effect && a.effect.getTiming().iterations !== Infinity).map((a) => a.finished.catch(() => {}))), new Promise((r) => setTimeout(r, 3000))])); } catch { /* the page is gone or busy: take the picture as it is */ }
  const file = path.join(shotDir, `${name}-${page.size}.png`);
  try { await page.screenshot({ path: file }); } catch (e) { console.error(`  (screenshot failed: ${e.message})`); }
  return file;
}

// What the web app has registered so far.
const registry = (page) => page.evaluate(() => ({
  views: MB._views.map((v) => ({ id: v.id, title: v.title })),
  tabs: MB._tabs.map((t) => ({ id: t.id, title: t.title })),
}));

const norm = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, " ").trim();

// A button keeps the standard height (--c-h, or --c-h-s for a small one) and, on a phone, reaches a 44 px tap area through an unseen ::after.
// Measures the visible height and hit-tests a point just outside the visible box (inside the 44 px area) at the bottom and the top edge.
async function buttonRule(page, selector, { small = false } = {}) {
  return page.evaluate(({ selector, small }) => {
    const el = document.querySelector(selector);
    if (!el) return { missing: true };
    const probe = document.createElement("div");
    probe.style.cssText = `position:absolute;visibility:hidden;height:var(${small ? "--c-h-s" : "--c-h"})`;
    document.body.appendChild(probe);
    const std = probe.getBoundingClientRect().height; probe.remove();
    const r = el.getBoundingClientRect();
    const phone = innerWidth <= 760;
    const reach = Math.max(0, Math.min(5, Math.floor((44 - r.height) / 2) - 1));
    const owns = (x, y) => { const e = document.elementFromPoint(x, y); return !!e && (e === el || el.contains(e)); };
    const cx = r.left + r.width / 2;
    return { h: r.height, std, phone, reach, hitBelow: owns(cx, r.bottom + reach + 0.5) || reach === 0, hitAbove: owns(cx, r.top - reach - 0.5) || reach === 0, outsideFar: !owns(cx, r.bottom + 12) };
  }, { selector, small });
}

module.exports = { buttonRule, BOT_TOKEN, projectPart, newBotByHand, openFold, botMenuItem, PORT, BASE, ROOT, FAST, SIZES, Skip, skip, sleep, api, botctl, waitFor, botByName, newPage, openApp, costsAll, openChat, sendViaApi, messages, shot, registry, norm, shotDir };
